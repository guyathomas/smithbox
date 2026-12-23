use sb_contract::{AppError, Project, Result};
use sb_settings::{Localization, Settings};
use serde::Serialize;
use ts_rs::TS;

use super::add::{enabled_references, IfTaken, InsertRows, NewNames, Place};
use crate::assets::ParamAssets;
use crate::bank::{ParamBanks, ParamDoc};
use crate::ui_tables::has_groups;

/// The copies that Duplicate makes of these rows, with the offset, amount and references of the settings
/// (`ParamRowDuplicate.DuplicateRows`). Without an offset they keep their ID and go behind the last of the rows, as they always
/// do in a table param that is listed by groups. `None` when there is nothing to copy.
pub fn duplicate(project: &Project, doc: &ParamDoc, rows: &[u32]) -> Result<Option<InsertRows>> {
    let settings = project.shared.get::<Settings>();
    let offset = settings.param_editor.Param_Toolbar_Duplicate_Offset;
    let amount = usize::try_from(settings.param_editor.Param_Toolbar_Duplicate_Amount).unwrap_or(0);
    let mut indices: Vec<_> = rows.iter().filter_map(|row| doc.index(*row)).collect();
    indices.sort_unstable();
    indices.dedup();
    let Some(last) = indices.last().filter(|_| amount > 0) else { return Ok(None) };
    // Before copying: a wrong amount could need more memory than there is
    let count = indices.len().saturating_mul(amount);
    let most = usize::from(u16::MAX);
    if count.saturating_add(doc.rows().len()) > most {
        let words = project.shared.get::<Localization>();
        let count = count.saturating_add(doc.rows().len());
        return Err(AppError::refused(words.format("PARAM_Edit_Too_Many_Rows", &[&doc.name, &count, &most])));
    }
    let once = indices.iter().map(|index| Ok(doc.param().copy_row(*index)?)).collect::<Result<Vec<_>>>()?;
    let copies = std::iter::repeat_n(once, amount).flatten().collect();
    // Rows with one ID are one group there, so the copies stay in it, and nothing refers to one of them
    if has_groups(project, doc)? {
        return Ok(Some(InsertRows::new(doc.id, copies, Place::At(last + 1), NewNames::Keep)));
    }
    let place = match offset {
        0 => Place::At(last + 1),
        offset => Place::ById(IfTaken::Next(offset)),
    };
    let action =
        InsertRows::new(doc.id, copies, place, NewNames::Suffix).moving(enabled_references(project, doc.param()));
    Ok(Some(action))
}

/// The params that rows of this one can be copied into: those in the same group of `Param Commutativity Groups`.
pub fn duplicate_targets<'a>(project: &'a Project, doc: &ParamDoc) -> Result<Vec<&'a ParamDoc>> {
    let banks = project.parts.get::<ParamBanks>()?;
    let groups = project.parts.get::<ParamAssets>()?.commutativity_groups.values();
    let group = groups.into_iter().find(|group| group.params.contains(&doc.name));
    let names = group.map_or(&[][..], |group| &group.params);
    Ok(names.iter().filter(|name| **name != doc.name).filter_map(|name| banks.primary.get(name)).collect())
}

/// Copies rows into another param of its group, by ID, as the settings for it say. An ID that the target has is replaced,
/// or the copy takes the next free one. `None` when there is nothing to copy.
pub fn duplicate_to(project: &Project, doc: &ParamDoc, rows: &[u32], target: &ParamDoc) -> Result<Option<InsertRows>> {
    if !duplicate_targets(project, doc)?.iter().any(|allowed| allowed.id == target.id) {
        return Err(AppError::invalid(format!("The rows of {} don't fit into {}", doc.name, target.name)));
    }
    let settings = project.shared.get::<Settings>();
    let if_taken = match settings.param_editor.Param_Toolbar_CommutativeDuplicate_ReplaceExistingRows {
        true => IfTaken::Replace,
        false => IfTaken::Next(settings.param_editor.Param_Toolbar_CommutativeDuplicate_Offset),
    };
    // In the order they were selected, as in C#
    let indices: Vec<_> = rows.iter().filter_map(|row| doc.index(*row)).collect();
    if indices.is_empty() {
        return Ok(None);
    }
    let size = target.param().row_size().unwrap_or(0);
    let copy = |index: &usize| Ok(doc.param().copy_row(*index)?.resized(size));
    let copies = indices.iter().map(copy).collect::<Result<_>>()?;
    let action = InsertRows::new(target.id, copies, Place::ById(if_taken), NewNames::Suffix);
    Ok(Some(action))
}

/// A field that a duplicate can move, and by which kinds: `Attack`, `Bullet`, `Behavior`, `SpEffect`, `Source`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ReferenceField {
    pub field: String,
    pub kinds: Vec<String>,
}

/// For the options of the Duplicate menu.
pub fn reference_fields(project: &Project, doc: &ParamDoc) -> Result<Vec<ReferenceField>> {
    let assets = project.parts.get::<ParamAssets>()?;
    let param = doc.param();
    let Some(meta) = param.param_type.as_deref().and_then(|param_type| assets.meta(param_type)) else {
        return Ok(Vec::new());
    };
    let field = |column: &sb_params::Column| {
        let kinds = &meta.fields.get(column.field_index())?.deep_copy_targets;
        let name = param.field(column)?.internal_name.clone();
        let kinds = kinds.iter().map(|kind| kind.trim().to_owned()).collect::<Vec<_>>();
        (!kinds.is_empty()).then_some(ReferenceField { field: name, kinds })
    };
    Ok(param.columns().iter().filter_map(field).collect())
}
