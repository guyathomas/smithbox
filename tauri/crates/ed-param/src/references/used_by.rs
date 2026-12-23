//! The rows that refer to a row (`ParamRowTools.cs`).

use sb_contract::services::used_by::{Subject, Use, UsedBy};
use sb_contract::{Project, Result, TaskContext};
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

use super::resolve::{as_id, holds, Rows};
use crate::assets::{FieldMeta, ParamRef};
use crate::edit_core::ParamField;
use crate::search_engine::RowRef;

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "UsesOfRow")]
pub struct Of {
    /// The name of the param.
    pub param: String,
    pub id: i32,
}

/// Everything that refers to a row, in every editor that is open.
pub fn all_uses(cx: &TaskContext, args: Of) -> Result<Vec<Use>> {
    let subject = Subject::ParamRow { param: args.param, id: args.id };
    let mut uses = Vec::new();
    for service in cx.shared().services::<dyn UsedBy>() {
        cx.check()?;
        uses.extend(service.uses(cx, &subject)?);
    }
    Ok(uses)
}

/// The rows of params, in the order of the params and of their fields. C# compares the ID with the bare value; here a row
/// counts when following its value leads to the row, also by an offset.
pub fn uses(project: &Project, param: &str, id: i32) -> Result<Vec<Use>> {
    let words = project.shared.get::<Localization>();
    let rows = Rows { banks: project.parts.get()?, assets: project.parts.get()?, words: &words };
    let Some(target) = rows.banks.primary.get(param) else { return Ok(Vec::new()) };
    // Row 0 of these stands for none
    if id == 0 && rows.meta(target).is_some_and(|meta| meta.row0_dummy) {
        return Ok(Vec::new());
    }
    let has_offsets = rows.meta(target).is_some_and(|meta| meta.fixed_offset != 0 || meta.offset_size > 0);
    let mut uses = Vec::new();
    for doc in rows.banks.primary.docs() {
        let Some(meta) = rows.meta(doc) else { continue };
        for column in doc.param().columns() {
            let Some(field) = meta.fields.get(column.field_index()) else { continue };
            let refs = refs_to(&rows, field, &target.name);
            if refs.is_empty() {
                continue;
            }
            let leads_there = |row: &RowRef| {
                let value = row.value(&ParamField::Column(*column)).ok().as_ref().and_then(as_id);
                let Some(value) = value else { return false };
                refs.iter().any(|link| {
                    let is_it = value.wrapping_add(link.offset) == id
                        || has_offsets
                            && rows.find(&link.param, link.offset, value).is_some_and(|found| found.row.id == id);
                    is_it && holds(row, link.condition.as_ref())
                })
            };
            let name = ParamField::Column(*column).name(doc.param());
            for row in RowRef::all(doc).into_iter().filter(leads_there) {
                let title = row.name.filter(|name| !name.is_empty());
                let title = title.unwrap_or_else(|| words.get("PARAM_References_Unnamed_Row"));
                uses.push(Use {
                    editor: "param".to_owned(),
                    text: format!("{} / {name} / {} {title}", doc.name, row.id),
                    command: Some(format!("param/select/-1/{}/{}", doc.name, row.id)),
                });
            }
        }
    }
    Ok(uses)
}

/// The references of a field to one param, with those by a group.
fn refs_to(rows: &Rows, field: &FieldMeta, param: &str) -> Vec<ParamRef> {
    let mut refs: Vec<_> = field.refs.iter().filter(|link| link.param == param).cloned().collect();
    let group = field.ref_group.as_ref().and_then(|name| rows.assets.field_reference_groups.get(name));
    if group.is_some_and(|group| group.instances.iter().any(|entry| entry.param == param)) {
        refs.push(ParamRef { param: param.to_owned(), offset: 0, condition: None });
    }
    refs
}
