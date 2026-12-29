//! McpParamTools and McpParamStructureTools. A row ID is not a unique key.
mod catalog;
mod columns;
mod edit;
mod icon;
pub(crate) use icon::icon;
mod mass;

use super::super::{
    params::{cell_text, name_of, require_param, ParamPart},
    source::{change, Group},
    EditorPart, Hints, Kind, Resource, Tool, ToolCall, ToolError, ToolResult,
};
use columns::{describe_param, get_row, param_fields, Columns};
use ed_param::{
    bank::{ParamBanks, ParamDoc},
    edit_core::{ParamField, ParamViews},
    search_engine::RowSearch,
};
use edit::{add_row, delete_rows, duplicate_row, set_fields, set_row_id_and_name};
use mass::{get_mass_edit_help, mass_edit_syntax, run_mass_edit};
use sb_contract::{Project, Registry};
use sb_edit::Edit;
use serde_json::{json, Value};

const MAX: usize = 500;

pub(super) fn register(r: &mut Registry) {
    Group::new("params", catalog::tools).reference(catalog::resources).register(r);
}

fn required<'a>(p: &'a Project, c: &ToolCall) -> ToolResult<&'a ParamDoc> {
    ParamPart.require(p)?;
    require_param(&p.parts.get::<ParamBanks>()?.primary, c.text("param"))
}

fn kind(doc: &ParamDoc) -> &str {
    doc.param().param_type.as_deref().unwrap_or_default()
}

fn row(doc: &ParamDoc, id: i32, occurrence: i32) -> ToolResult<usize> {
    let mut rows = doc.rows_with_id(id);
    let first = rows.next().ok_or_else(|| {
        ToolError::new(format!("{} has no row with ID {id}.", doc.param().param_type.as_deref().unwrap_or("The param")))
    })?;
    if occurrence == 0 {
        return Ok(first);
    }
    let count = 1 + rows.len();
    usize::try_from(occurrence).ok().and_then(|i| rows.nth(i - 1)).ok_or_else(|| {
        ToolError::new(format!("Row ID {id} appears {count} time(s); occurrence must be 0 to {}.", count - 1))
    })
}

fn list_params(c: &ToolCall) -> ToolResult<Value> {
    let filter = c.trimmed("filter").map(str::to_lowercase);
    c.read(|p| {
        ParamPart.require(p)?;
        let docs = p.parts.get::<ParamBanks>()?.primary.docs();
        let mut rows = docs
            .filter(|d| filter.as_ref().is_none_or(|f| d.name.to_lowercase().contains(f)))
            .map(|d| json!({"name":d.name,"rows":d.param().rows().len(),"modified":p.documents().is_unsaved(d.id)}))
            .collect::<Vec<_>>();
        rows.sort_by_cached_key(|r| r["name"].as_str().unwrap_or_default().to_lowercase());
        Ok(json!({"count":rows.len(),"params":rows}))
    })
}

fn brief(doc: &ParamDoc, i: usize) -> Value {
    json!({"id":doc.param().rows()[i].id,"name":name_of(doc,i)})
}

fn list_rows(c: &ToolCall) -> ToolResult<Value> {
    let filter = c.trimmed("nameFilter").map(str::to_lowercase);
    let offset = c.integer("offset").max(0) as usize;
    c.read(|p| {
        let doc = required(p, c)?;
        let hits = doc.param().rows().iter().enumerate().filter(|(_, r)| {
            filter.as_ref().is_none_or(|f| r.name.as_deref().is_some_and(|n| n.to_lowercase().contains(f)))
        });
        let mut total = 0;
        let mut rows = Vec::new();
        for (i, _) in hits {
            if total >= offset && rows.len() < c.limit("limit", MAX) {
                rows.push(brief(doc, i));
            }
            total += 1;
        }
        Ok(json!({"param":kind(doc),"total":total,"offset":offset,"rows":rows}))
    })
}

fn find_rows(c: &ToolCall) -> ToolResult<Value> {
    let query = c.text("query");
    c.read(|p| {
        let doc = required(p, c)?;
        let view = p.parts.get::<ParamViews>()?.active();
        let found = RowSearch::parse(query, false)
            .run(p, view, doc.id)
            .map_err(|e| ToolError::new(format!("The row search '{query}' could not be run: {}", e.message)))?;
        let rows = found
            .iter()
            .take(c.limit("limit", MAX))
            .filter_map(|&uid| doc.index(uid).map(|i| brief(doc, i)))
            .collect::<Vec<_>>();
        Ok(json!({"param":kind(doc),"total":found.len(),"rows":rows}))
    })
}
