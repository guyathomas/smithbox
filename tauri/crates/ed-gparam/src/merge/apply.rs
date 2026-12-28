//! Resolve each key again, checking only the part of the file an item will replace. Keeping the
//! IDs of surviving objects also keeps the selection and edits from the other views intact.
use sb_contract::{AppError, DocId, HistoryId, Project, Result};
use sb_edit::Edit;

use super::engine::{same_field, same_frames, same_group, slots, Change, Header, Operation, Slot};
use crate::gparam_core::{GparamDoc, GparamEdit, GparamFiles};

pub(super) fn doc(project: &Project, id: DocId) -> Result<&GparamDoc> {
    project.parts.get::<GparamFiles>()?.doc(id).ok_or_else(|| AppError::not_found("GPARAM file closed"))
}

fn group_id(file: &GparamDoc, slot: &Slot) -> Option<u32> {
    file.groups().iter().copied().filter(|id| file.group(*id).is_some_and(|g| g.key == *slot.key)).nth(slot.occurrence)
}

fn field_id(file: &GparamDoc, group: u32, slot: &Slot) -> Option<u32> {
    file.group(group)?
        .fields
        .iter()
        .copied()
        .filter(|id| file.field(*id).is_some_and(|f| f.key == *slot.key))
        .nth(slot.occurrence)
}

/// None for a stale item. Two actions are needed if the number of keyframes changes.
fn actions(project: &Project, file: &GparamDoc, item: &Change) -> Result<Option<Vec<GparamEdit>>> {
    let group = item.group.as_ref().and_then(|slot| group_id(file, slot));
    let field = group.zip(item.field.as_ref()).and_then(|(group, key)| field_id(file, group, key));
    let mut actions = Vec::new();
    let edit = match &item.operation {
        Operation::Header(swap) => {
            let header = Header::from(file.header());
            if !swap.matches(Some(&header), PartialEq::eq) {
                return Ok(None);
            }
            let Some(Header(a, b, c)) = swap.theirs else { return Ok(None) };
            GparamEdit::set_header(project, file.id, a, b, c)?
        }
        Operation::Group(swap, order) => {
            let old = group.and_then(|id| file.to_param(id));
            if !swap.matches(old.as_ref(), same_group) {
                return Ok(None);
            }
            match (group, &swap.theirs, &item.group) {
                (Some(id), None, _) => GparamEdit::delete_groups(project, &[id])?,
                (None, Some(new), Some(key)) => {
                    let keys =
                        slots(file.groups().iter().filter_map(|id| file.group(*id).map(|g| (g.key.as_str(), *id))));
                    let index = order.insert_at(key, |slot| keys.get_index_of(slot));
                    GparamEdit::insert_group(project, file.id, new.clone(), index)?
                }
                _ => return Ok(None),
            }
        }
        Operation::GroupText(swap) => {
            let Some((id, g)) = group.and_then(|id| Some((id, file.group(id)?))) else { return Ok(None) };
            if !swap.matches(Some(&(g.name.clone(), g.comments.clone())), PartialEq::eq) {
                return Ok(None);
            }
            let Some((name, comments)) = swap.theirs.clone() else { return Ok(None) };
            GparamEdit::set_group_texts(project, id, name, comments)?
        }
        Operation::Field(swap, order) => {
            let Some((group, g)) = group.and_then(|id| Some((id, file.group(id)?))) else { return Ok(None) };
            let old = field.and_then(|id| file.to_field(id));
            if !swap.matches(old.as_ref(), same_field) {
                return Ok(None);
            }
            match (field, &swap.theirs, &item.field) {
                (Some(id), None, _) => GparamEdit::delete_fields(project, &[id])?,
                (Some(id), Some(new), _) => GparamEdit::import_field(project, group, new.clone(), Some(id))?,
                (None, Some(new), Some(key)) => {
                    let keys = slots(g.fields.iter().filter_map(|id| file.field(*id).map(|f| (f.key.as_str(), *id))));
                    let index = order.insert_at(key, |slot| keys.get_index_of(slot));
                    GparamEdit::insert_field(project, group, new.clone(), index)?
                }
                _ => return Ok(None),
            }
        }
        Operation::FieldText(swap) => {
            let Some((id, f)) = field.and_then(|id| Some((id, file.field(id)?))) else { return Ok(None) };
            if !swap.matches(Some(&(f.name.clone(), f.unk)), PartialEq::eq) {
                return Ok(None);
            }
            let Some((name, unk)) = swap.theirs.clone() else { return Ok(None) };
            GparamEdit::set_field_texts(project, id, name, unk)?
        }
        Operation::Frames(swap, order, id, ty) => {
            let Some((field, f)) = field.and_then(|id| Some((id, file.field(id)?))) else { return Ok(None) };
            if f.value_type != *ty {
                return Ok(None);
            }
            let (uids, old): (Vec<_>, Vec<_>) =
                file.rows(field).filter(|(_, row)| row.id == *id).map(|(uid, row)| (uid, row.clone())).unzip();
            if !swap.matches((!old.is_empty()).then_some(&old), |a, b| same_frames(a, b)) {
                return Ok(None);
            }
            match &swap.theirs {
                None => GparamEdit::delete_rows(project, &uids)?,
                Some(rows) if rows.len() == old.len() => {
                    GparamEdit::set_rows(project, uids.into_iter().zip(rows.iter().cloned()).collect())?
                }
                Some(rows) => {
                    let index = if uids.is_empty() {
                        order.insert_at(id, |other| {
                            f.rows.iter().rposition(|uid| file.row(*uid).is_some_and(|row| row.id == *other))
                        })
                    } else {
                        actions.extend(GparamEdit::delete_rows(project, &uids)?);
                        f.rows
                            .iter()
                            .position(|uid| *uid == uids[0])
                            .ok_or_else(|| AppError::internal("Missing keyframe"))?
                    };
                    GparamEdit::insert_rows(project, field, rows.clone(), index)?
                }
            }
        }
    };
    actions.extend(edit);
    Ok(Some(actions))
}

fn execute(project: &mut Project, history: HistoryId, edits: impl IntoIterator<Item = GparamEdit>) -> Result<()> {
    for edit in edits {
        project.execute(history, Box::new(edit))?;
    }
    Ok(())
}

pub(super) fn apply<'a>(
    project: &mut Project,
    history: HistoryId,
    file: DocId,
    changes: impl Iterator<Item = (&'a str, &'a Change)>,
    stale: &mut Vec<String>,
) -> Result<usize> {
    let mut changes: Vec<_> = changes.collect();
    changes.sort_by_key(|(_, change)| change.order());
    let mut applied = 0;
    for (path, change) in changes {
        let Some(edits) = actions(project, doc(project, file)?, change)? else {
            stale.push(path.to_owned());
            continue;
        };
        if edits.is_empty() {
            continue;
        }
        if applied == 0 {
            execute(project, history, GparamEdit::begin_merge(project, file)?)?;
        }
        execute(project, history, edits)?;
        applied += 1;
    }
    if applied > 0 {
        execute(project, history, GparamEdit::end_merge(project, file)?)?;
    }
    Ok(applied)
}
