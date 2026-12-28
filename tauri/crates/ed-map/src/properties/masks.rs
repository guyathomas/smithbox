//! Posed body assets encode three selectors as pairs of decimal digits.
//! Editing one pair preserves the others on *each* selected asset.
//! Clearing the pose clears the whole mask (-1), as in the C# editor.

use crate::{
    actions::set_fields,
    entities::Role,
    session::{MapSession, NewValue},
};
use sb_contract::{AppError, Decoration, Project, ProjectType, PropertyRow, Registry, Result, Target};
use sb_edit::Edit;
use sb_maps::meta::{AssetMaskEntry, AssetMaskSection, MapData};
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;
use ts_rs::TS;

pub(super) fn register(r: &mut Registry) {
    r.edit("map/properties/asset-mask", change);
}

const POWERS: [i32; 3] = [10_000, 100, 1];
fn field(project: &Project) -> Option<&'static str> {
    match project.parts.get::<ProjectModel>().ok()?.descriptor.project_type {
        ProjectType::ER => Some("UnkModelMaskAndAnimID"),
        ProjectType::NR => Some("Unk58"),
        _ => None,
    }
}

#[derive(Deserialize, Serialize, PartialEq, Eq, TS)]
struct MaskValues {
    model: String,
    objects: Vec<(u32, i32)>,
}
#[derive(Deserialize, TS)]
struct MaskChange {
    values: MaskValues,
    section: usize,
    mask: Option<u8>,
}

fn choices(entry: &AssetMaskEntry, section: usize) -> impl Iterator<Item = (u8, &str)> {
    let values: &[AssetMaskSection] = match section {
        0 => &entry.section_one,
        1 => &entry.section_two,
        2 => &entry.section_three,
        _ => &[],
    };
    let mut seen = HashSet::new();
    values.iter().filter_map(move |choice| {
        let mask = choice.mask.parse::<u8>().ok()?;
        (mask < 100 && seen.insert(mask)).then_some((mask, choice.name.as_str()))
    })
}

fn read<'a>(project: &'a Project, ids: &[u32], path: &str) -> Option<(MaskValues, &'a AssetMaskEntry)> {
    if path != field(project)? {
        return None;
    }
    let maps = project.parts.get::<MapSession>().ok()?;
    let first = *ids.first()?;
    let name = maps.map_of(first).ok()?.value(first, "ModelName").ok()?;
    let model = name.as_str()?;
    let entry = project.parts.get::<MapData>().ok()?.asset_masks.get(model)?;
    let mut objects = Vec::new();
    let mut seen = HashSet::new();
    for &id in ids {
        let map = maps.map_of(id).ok()?;
        if !seen.insert(id)
            || !matches!(map.entity(id).ok()?.role(), Some(Role::Asset | Role::DummyAsset))
            || map.value(id, "ModelName").ok()? != name
        {
            return None;
        }
        let mask = i32::try_from(map.value(id, path).ok()?.as_integer()?).ok()?;
        if !(-1..=999_999).contains(&mask) {
            return None;
        }
        objects.push((id, mask));
    }
    Some((MaskValues { model: model.to_owned(), objects }, entry))
}

fn pair(value: i32, section: usize) -> Option<u8> {
    let value = (value >= 0).then(|| (value / POWERS[section] % 100) as u8)?;
    (section == 2 || value > 0).then_some(value)
}
fn replace(value: i32, section: usize, next: Option<u8>) -> i32 {
    if (section == 2 || value == -1) && next.is_none() {
        return -1;
    }
    let step = POWERS[section];
    let value = value.max(0);
    value - (value / step % 100) * step + i32::from(next.unwrap_or_default()) * step
}

pub(super) fn decorate(project: &Project, target: &Target, row: &mut PropertyRow) {
    if !matches!(row.path.as_str(), "UnkModelMaskAndAnimID" | "Unk58") {
        return;
    }
    let Some((values, entry)) = read(project, &target.objects, &row.path) else { return };
    let mut sections = Vec::new();
    for section in 0..3 {
        let choices: Vec<_> = choices(entry, section).collect();
        if choices.is_empty() {
            continue;
        }
        let current = pair(values.objects[0].1, section);
        let mixed = values.objects.iter().any(|(_, mask)| pair(*mask, section) != current);
        sections.push(json!({ "section":section,"choices":choices,"current":current,"mixed":mixed }));
    }
    if !sections.is_empty() {
        let data = json!({ "values":values,"sections":sections });
        row.decorations.push(Decoration::Custom { name: "map/mask".into(), data });
    }
}

fn change(project: &mut Project, args: MaskChange) -> Result<()> {
    project.take_back()?;
    let stale = || AppError::conflict("The selected model or mask changed. Refresh its properties.");
    let path = field(project).ok_or_else(stale)?;
    let MaskChange { values, section, mask } = args;
    let ids: Vec<_> = values.objects.iter().map(|&(id, _)| id).collect();
    let (actual, entry) = read(project, &ids, path).ok_or_else(stale)?;
    if values != actual || !choices(entry, section).any(|(m, _)| mask.is_none_or(|value| value == m)) {
        return Err(stale());
    }
    let mut changes = Vec::new();
    for (object, value) in values.objects {
        let value = replace(value, section, mask);
        changes.push(NewValue { object, path: path.parse()?, value: value.into() });
    }
    if let Some(step) = set_fields(project, changes)? {
        step.run(project)?;
    }
    Ok(())
}
