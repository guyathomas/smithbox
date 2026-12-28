//! McpTextTools and McpTextStructureTools.
mod catalog;
mod edit;

use super::super::{
    source::{change_at, Group},
    text::{history, require_file, require_fmg, table, TextPart},
    tools::vanilla::refused,
    EditorPart, Hints, Kind, Tool, ToolCall, ToolError, ToolResult,
};
use ed_text::text_core::{language_name, read_containers, Container, TextBanks};
use edit::{change_text_id, delete_text, duplicate_text, set_text};
use sb_contract::{Project, Registry, TaskContext};
use sb_edit::Edit;
use serde_json::{json, Value};

const MAX: usize = 500;

pub(super) fn register(r: &mut Registry) {
    Group::new("text", catalog::tools).register(r);
}

fn files<'a>(p: &'a Project, c: &ToolCall) -> ToolResult<Vec<&'a Container>> {
    TextPart.require(p)?;
    let bank = &p.parts.get::<TextBanks>()?.primary;
    let mut files = match c.trimmed("file") {
        Some(name) => vec![require_file(bank, name)?],
        None => bank.containers().iter().collect(),
    };
    if let Some(language) = c.trimmed("language").map(str::to_lowercase) {
        files.retain(|file| {
            language_name(file.language).to_lowercase().contains(&language)
                || file.file.path.as_str().to_lowercase().contains(&language)
        });
    }
    files.sort_by_key(|f| f.file.path.as_str());
    Ok(files)
}

// A project may have loaded only the preferred language. Read only the
// matching languages here, outside the project lock.
fn prepare(c: &ToolCall) -> ToolResult<sb_contract::ProjectId> {
    let (project, ids) = c.read(|p| {
        let ids =
            files(p, c)?.iter().filter(|f| !f.is_read() && f.problem().is_none()).map(|f| f.id).collect::<Vec<_>>();
        Ok((p.id, ids))
    })?;
    if !ids.is_empty() {
        let cx = TaskContext::detached(c.host(), Some(project));
        for chunk in ids.chunks(16) {
            if c.is_cancelled() {
                return Err(ToolError::new("Cancelled."));
            }
            read_containers(&cx, chunk)?;
        }
    }
    Ok(project)
}

fn list_text_files(c: &ToolCall) -> ToolResult<Value> {
    let id = prepare(c)?;
    c.read_at(id, |p| {
        let files = files(p, c)?
            .into_iter()
            .map(|f| {
                json!({
                    "path":f.file.path.as_str(),"language":language_name(f.language),"fmgs":f.fmgs().len(),
                    "modified":f.fmgs().iter().any(|d|p.documents().is_unsaved(d.id))
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({"count":files.len(),"files":files}))
    })
}
fn list_fmgs(c: &ToolCall) -> ToolResult<Value> {
    let id = TextPart.read_file(c)?;
    c.read_at(id,|p|{
        TextPart.require(p)?;
        let file=require_file(&p.parts.get::<TextBanks>()?.primary,c.text("file"))?;
        let mut docs=file.fmgs().iter().collect::<Vec<_>>();
        docs.sort_by_key(|d|d.fmg_id);
        let fmgs=docs.iter().map(|d|json!({"id":d.fmg_id,"name":d.name,"entries":d.entries().len(),"modified":p.documents().is_unsaved(d.id)})).collect::<Vec<_>>();
        Ok(json!({"path":file.file.path.as_str(),"language":language_name(file.language),"fmgs":fmgs}))
    })
}
fn get_text(c: &ToolCall) -> ToolResult<Value> {
    let id = TextPart.read_file(c)?;
    c.read_at(id, |p| {
        TextPart.require(p)?;
        let (file, doc) = require_fmg(p.parts.get::<TextBanks>()?, c)?;
        let path = file.file.path.as_str();
        if let Some(ids) = c.value("ids").as_array().filter(|ids| !ids.is_empty()) {
            let entries = ids
                .iter()
                .take(MAX)
                .filter_map(Value::as_i64)
                .map(|id| {
                    let found = doc.first_with_id(id as i32).map(|i| &doc.entries()[i]);
                    json!({"id":id,"found":found.is_some(),"text":found.map(|e|&e.text)})
                })
                .collect::<Vec<_>>();
            return Ok(json!({"path":path,"fmg":doc.name,"entries":entries}));
        }
        let offset = c.integer("offset").max(0) as usize;
        let entries = doc
            .entries()
            .iter()
            .skip(offset)
            .take(c.limit("limit", MAX))
            .map(|e| json!({"id":e.id,"text":e.text}))
            .collect::<Vec<_>>();
        Ok(json!({"path":path,"fmg":doc.name,"total":doc.entries().len(),"offset":offset,"entries":entries}))
    })
}
fn search_text(c: &ToolCall) -> ToolResult<Value> {
    let query = c.text("query").to_lowercase();
    if query.is_empty() {
        return Err(ToolError::new("query is required."));
    }
    let id = prepare(c)?;
    c.read_at(id,|p|{
        let max=c.limit("limit",MAX);
        let mut results=vec![];
        let mut total=0;
        for file in files(p,c)? {
            if c.is_cancelled(){return Err(ToolError::new("Cancelled."))}
            let fmgs=match c.trimmed("fmg"){
                Some(name)=>std::slice::from_ref(table(file,Some(name))?),
                None=>file.fmgs(),
            };
            for doc in fmgs{
                for entry in doc.entries(){
                    if !entry.text.as_ref().is_some_and(|s|s.to_lowercase().contains(&query)){continue}
                    total+=1;
                    if results.len()<max {
                        results.push(json!({"path":file.file.path.as_str(),"fmg":doc.name,"fmgId":doc.fmg_id,"id":entry.id,"text":entry.text}));
                    }
                }
            }
        }
        Ok(json!({"total":total,"returned":results.len(),"results":results}))
    })
}
