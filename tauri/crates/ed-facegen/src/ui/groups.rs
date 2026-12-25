//! Copies a group of fields from one face to others.

use sb_contract::{Changes, Project, Registry, Result};
use serde::Deserialize;
use ts_rs::TS;

use super::fields::group_at;
use crate::facegen_core::{edit_name, group_infos, row_of, set_fields, CopiedGroup, FaceParams, FaceView, SetKind};

pub fn register(r: &mut Registry) {
    r.edit("facegen/group/copy", copy);
    r.edit("facegen/group/paste", paste);
}

/// Copies the values of a group, with those that the search hides.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct CopyFaceGroup {
    pub row: u32,
    /// The path that the group has in the property grid.
    pub path: String,
}

/// Gives faces the group that was copied last. Only the fields that their param has, so a group of the other face param pastes what
/// the two share.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct PasteFaceGroup {
    pub rows: Vec<u32>,
}

fn copy(project: &mut Project, args: CopyFaceGroup) -> Result<()> {
    let params = FaceParams::of(project)?;
    let (doc, index) = params.find(args.row)?;
    let row = row_of(doc, index);
    let groups = group_infos(project, &params, doc);
    let group = group_at(&groups, &args.path)?;
    let names = group.fields.iter().flat_map(|field| &field.names);
    let values = names.filter_map(|name| Some((name.clone(), row.value(name)?.to_f64().ok()?))).collect();
    let copied = CopiedGroup { title: group.title.clone(), param: doc.name.clone(), values };
    project.parts.get::<FaceView>()?.copy(project, copied);
    Ok(())
}

/// Null when nothing was copied, or nothing changes.
fn paste(project: &mut Project, args: PasteFaceGroup) -> Result<Option<Changes>> {
    let Some(copied) = project.parts.get::<FaceView>()?.copied() else { return Ok(None) };
    let rows: Vec<_> = args.rows.into_iter().map(|row| (row, copied.values.clone())).collect();
    let name = edit_name(project, &SetKind::Group { title: copied.title }, &rows)?;
    set_fields(project, &rows, name)
}
