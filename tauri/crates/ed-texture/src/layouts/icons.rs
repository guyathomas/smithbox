//! Which cell is the icon of a param's field (`IconIndex.cs`), and which rows show a cell (`IconUsage.cs`).
//!
//! The icon configurations of the params name the start of the cells' names and the sheets to look at. The first cell with a
//! number is the icon, and hides later ones with it.

use std::collections::{BTreeMap, HashSet};

use ed_param::assets::{IconConfiguration, ParamAssets};
use ed_param::bank::{ParamBanks, ParamDoc};
use sb_contract::{DocId, Project, Result};
use sb_params::Column;
use sb_project::project_model::names::culture_order;
use serde::Serialize;
use ts_rs::TS;

use super::bank::{same, LayoutBank, LayoutContainer};
use super::edit::Edited;
use super::layout::{cells_of, sheet_of};

/// Where an icon is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconCell {
    pub cell: u32,
    pub name: String,
    pub sheet: String,
    /// The binder with its layout, or the layouts of Smithbox.
    pub container: DocId,
}

/// The starts of the names that a configuration has icons for (`IconIndex.AllPrefixes`).
fn prefixes(group: &IconConfiguration) -> Vec<&str> {
    match group.sub_texture_prefix.as_str() {
        "AC6-Weapon" => vec!["WP_A_", "WP_R_", "WP_L_"],
        "AC6-Armor" => ARMOR.map(|(_, prefix)| prefix).to_vec(),
        prefix => vec![prefix],
    }
}

/// The flags of a row that say what kind of armour it is.
const ARMOR: [(&str, &str); 4] =
    [("headEquip", "HD_M_"), ("bodyEquip", "BD_M_"), ("armEquip", "AM_M_"), ("legEquip", "LG_M_")];

/// Those that a row is looked up with, in this order (`IconIndex.GetPrefixes`).
fn prefixes_of<'a>(group: &'a IconConfiguration, param: &ParamDoc, row: usize) -> Vec<&'a str> {
    if group.sub_texture_prefix != "AC6-Armor" {
        return prefixes(group);
    }
    let is_set = |flag: &str| {
        let column = param.param().column(flag);
        column.and_then(|column| number(param, row, column)) == Some(1)
    };
    // The last one counts
    vec![ARMOR.iter().rev().find(|(flag, _)| is_set(flag)).map_or("", |(_, prefix)| prefix)]
}

fn number(param: &ParamDoc, row: usize, column: &Column) -> Option<i32> {
    param.param().value(row, column).ok()?.to_i32().ok()
}

/// The number of an icon: `MENU_ItemIcon_01234.png` is 1234 of `MENU_ItemIcon_`. A second number is allowed, because the map
/// icons of Nightreign have one. The placeholders of the games, such as `MENU_ItemIcon_00000d`, are no icons.
pub fn icon_number(name: &str, prefix: &str) -> Option<i32> {
    let stem = name.len().checked_sub(4).filter(|dot| name.is_char_boundary(*dot));
    let name = stem.filter(|dot| name[*dot..].eq_ignore_ascii_case(".png")).map_or(name, |dot| &name[..dot]);
    let rest = name.strip_prefix(prefix)?;
    let end = rest.find(|character: char| !character.is_ascii_digit()).unwrap_or(rest.len());
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let is_whole = rest[end..].is_empty() || rest[end..].strip_prefix('_').is_some_and(is_number);
    is_whole.then(|| rest[..end].parse().ok()).flatten()
}

/// Low sheets have other sizes and places, so they aren't looked at when there is a high one.
fn has_high(container: &LayoutContainer, all: &[LayoutContainer]) -> bool {
    let Some(low) = container.entry.as_ref().filter(|_| container.is_low()) else { return false };
    let (folder, name) = (low.path.parent(), low.name.to_lowercase());
    all.iter().filter_map(|other| other.entry.as_ref()).any(|high| {
        let other = high.path.parent();
        let beside = folder.key().strip_suffix("/low").is_some_and(|start| other.key() == format!("{start}/hi"));
        let is_named = name.strip_suffix("_l").is_some_and(|start| high.name.to_lowercase() == format!("{start}_h"));
        beside && same(&high.name, &low.name) || is_named && other == folder
    })
}

/// The type of an atlas can name configurations that it belongs to.
fn names_group(kind: Option<String>, group: &IconConfiguration) -> bool {
    !group.name.is_empty() && kind.is_some_and(|kind| kind.split(',').any(|name| same(name.trim(), &group.name)))
}

impl LayoutBank {
    /// The cells with a number for one start of their names, in the order a configuration looks at them: its own file first, then
    /// the sheets that it lists. The first is the icon.
    pub fn icons(&self, group: &IconConfiguration, prefix: &str) -> BTreeMap<i32, Vec<IconCell>> {
        let mut icons = BTreeMap::<i32, Vec<IconCell>>::new();
        let mut containers: Vec<_> =
            self.containers().iter().filter(|container| !has_high(container, self.containers())).collect();
        let is_own =
            |container: &LayoutContainer| container.entry.as_ref().is_some_and(|entry| same(&entry.name, &group.file));
        containers.sort_by_key(|container| !is_own(container));
        for container in containers {
            let is_restricted = group.restrict_to_internal_files.unwrap_or(container.entry.is_none());
            let mut atlases = Vec::new();
            for atlas in container.layouts.iter().flat_map(|layout| layout.atlases()) {
                let sheet = sheet_of(atlas);
                let listed = group.internal_files.iter().position(|file| same(file, &sheet));
                let place = match listed {
                    Some(place) => place,
                    None if names_group(atlas.get("type"), group) => usize::MAX - 1,
                    None => usize::MAX,
                };
                if place != usize::MAX || !is_restricted {
                    atlases.push((place, sheet, atlas));
                }
            }
            atlases.sort_by_key(|(place, ..)| *place);
            for (_, sheet, atlas) in atlases {
                for cell in cells_of(atlas) {
                    let name = cell.get("name").unwrap_or_default();
                    let Some(number) = icon_number(&name, prefix) else { continue };
                    let found = IconCell { cell: cell.id, name, sheet: sheet.clone(), container: container.doc };
                    icons.entry(number).or_default().push(found);
                }
            }
        }
        icons
    }
}

/// A row whose field has the number of a cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IconUse {
    pub param: String,
    pub row: i32,
    pub row_name: String,
    pub field: String,
    /// The icon configuration.
    pub group: String,
    pub icon: i32,
    /// Another cell with the number comes first, and the row shows that one.
    pub instead: Option<ShownInstead>,
    /// The link to the row.
    pub link: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ShownInstead {
    pub name: String,
    pub sheet: String,
    /// The path of the binder, or `bundled`.
    pub binder: String,
}

/// What shows the first selected cell of a view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum CellUses {
    /// No cell is selected.
    None,
    /// It is on a low sheet. Icons are looked up on the high one.
    Low,
    /// The params aren't loaded.
    NoParams,
    Rows {
        /// Those that show the cell come first.
        rows: Vec<IconUse>,
        /// The params with icons. The rows can be different when one of them is.
        docs: Vec<DocId>,
    },
}

/// The rows whose icon is the first selected cell of a view, and those that would show it if another cell didn't come first.
pub fn cell_uses(project: &Project, view: u32) -> Result<CellUses> {
    let edited = Edited::shown(project, view)?;
    let Some(cell) = edited.selected.first() else { return Ok(CellUses::None) };
    let bank = project.parts.get::<LayoutBank>()?;
    if bank.atlas(edited.atlas.id)?.container.is_low() {
        return Ok(CellUses::Low);
    }
    let (Ok(params), Ok(assets)) = (project.parts.get::<ParamBanks>(), project.parts.get::<ParamAssets>()) else {
        return Ok(CellUses::NoParams);
    };
    let fields = icon_fields(params, assets);
    let docs: HashSet<_> = fields.iter().map(|(param, ..)| param.id).collect();
    let name = cell.get("name").unwrap_or_default();

    let mut uses = Vec::new();
    for group in assets.icon_configurations.values() {
        let fields: Vec<_> = fields.iter().filter(|(_, _, of)| *of == group.name).collect();
        let found: Vec<_> =
            prefixes(group).into_iter().filter_map(|prefix| Some((prefix, icon_number(&name, prefix)?))).collect();
        if fields.is_empty() || found.is_empty() {
            continue;
        }
        let maps: Vec<_> = prefixes(group).into_iter().map(|prefix| (prefix, bank.icons(group, prefix))).collect();
        let first = |prefix: &str, icon: i32| -> Option<&Vec<IconCell>> {
            maps.iter().find(|(of, _)| *of == prefix)?.1.get(&icon)
        };
        for (prefix, icon) in found {
            // The configuration may not look at its sheet
            if !first(prefix, icon).is_some_and(|cells| cells.iter().any(|other| other.cell == cell.id)) {
                continue;
            }
            for (param, column, _) in &fields {
                for (index, row) in param.param().rows().iter().enumerate() {
                    if number(param, index, column) != Some(icon) {
                        continue;
                    }
                    let prefixes = prefixes_of(group, param, index);
                    if !prefixes.contains(&prefix) {
                        continue;
                    }
                    let shown = prefixes.iter().find_map(|prefix| first(prefix, icon)?.first());
                    let instead = shown.filter(|shown| shown.cell != cell.id);
                    uses.push(IconUse {
                        param: param.name.clone(),
                        row: row.id,
                        row_name: row.name.as_deref().unwrap_or_default().to_owned(),
                        field: param.param().field(column).map_or(String::new(), |field| field.internal_name.clone()),
                        group: group.name.clone(),
                        icon,
                        instead: instead.map(|shown| shown_instead(bank, shown)).transpose()?,
                        link: format!("param/select/-1/{}/{}", param.name, row.id),
                    });
                }
            }
        }
    }
    let mut known = HashSet::new();
    uses.retain(|usage| known.insert((usage.param.clone(), usage.row, usage.field.clone())));
    uses.sort_by(|a, b| {
        let is_hidden = a.instead.is_some().cmp(&b.instead.is_some());
        is_hidden.then_with(|| culture_order(&a.param, &b.param)).then(a.row.cmp(&b.row))
    });
    let mut docs: Vec<_> = docs.into_iter().collect();
    docs.sort_unstable();
    Ok(CellUses::Rows { rows: uses, docs })
}

fn shown_instead(bank: &LayoutBank, shown: &IconCell) -> Result<ShownInstead> {
    let entry = &bank.container(shown.container)?.entry;
    let binder = entry.as_ref().map_or("bundled", |entry| entry.path.as_str()).to_owned();
    Ok(ShownInstead { name: shown.name.clone(), sheet: shown.sheet.clone(), binder })
}

/// The fields of the project's params that are icons, with the names of their configurations.
fn icon_fields<'a>(params: &'a ParamBanks, assets: &'a ParamAssets) -> Vec<(&'a ParamDoc, &'a Column, &'a str)> {
    let mut fields = Vec::new();
    for doc in params.primary.docs() {
        let Some(meta) = doc.param().param_type.as_deref().and_then(|kind| assets.meta(kind)) else { continue };
        for column in doc.param().columns() {
            let group = meta.fields.get(column.field_index()).and_then(|field| field.icon_config.as_deref());
            fields.extend(group.filter(|group| !group.is_empty()).map(|group| (doc, column, group)));
        }
    }
    fields
}
