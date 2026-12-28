//! MCP Graphics Param tools. Group and field names are aliases for keys.
//! Keep row identities even when a field has several times for one ID.
mod catalog;
mod edit;
mod values;
mod vanilla;

use super::super::{
    source::{change_at, current, status, Group as Source},
    tools::vanilla::refused,
    EditorPart, Hints, Kind, Tool, ToolCall, ToolError, ToolResult,
};
use ed_gparam::{
    gparam_core::{self, Change, Field, GparamDoc, GparamEdit, GparamFiles, Group, Value as Cell, ValueRow, ValueType},
    ui::GparamViews,
};
use edit::{add_gparam_value, delete_gparam_values, set_gparam_value_id, set_gparam_values};
use sb_contract::{DocId, HistoryId, Project, ProjectId, Registry, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::FileEntry;
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Source::new("gparams", catalog::tools).register(r);
}
struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "gparams"
    }
    fn id(&self) -> &'static str {
        "gparam"
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("graphics param", "graphics param file(s)")
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        if p.parts.get::<GparamFiles>().is_err() {
            return Err(ToolError::new("The Graphics Param Editor is not enabled for this project."));
        }
        let views = p.parts.get::<GparamViews>()?;
        if views.get(views.active()).is_err() {
            return Err(ToolError::new("The Graphics Param Editor has no open view."));
        }
        Ok(())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        Ok(HistoryId { editor: self.id(), view: p.parts.get::<GparamViews>()?.active() })
    }
    fn compare(&self, c: &ToolCall) -> ToolResult<Value> {
        vanilla::compare(c)
    }
    fn revert(&self, c: &ToolCall) -> ToolResult<Value> {
        vanilla::revert(c)
    }
}

fn list_gparams(c: &ToolCall) -> ToolResult<Value> {
    let filter = c.trimmed("filter").map(str::to_lowercase);
    let offset = c.integer("offset").max(0) as usize;
    c.read(|p| {
        Part.require(p)?;
        let loaded = p.parts.get::<GparamFiles>()?;
        let mut matching = gparam_core::list(p)?
            .iter()
            .filter(|f| filter.as_ref().is_none_or(|q| f.name.to_lowercase().contains(q)))
            .collect::<Vec<_>>();
        matching.sort_by_cached_key(|f| f.name.to_lowercase());
        let files = matching
            .iter()
            .skip(offset)
            .take(c.limit("limit", 1000))
            .map(|f| {
                let doc = loaded.docs().find(|d| d.file.path == f.path);
                json!({"name":f.name,"extension":f.extension.as_ref(),"path":f.path.as_str(),"loaded":doc.map(|_|true),
                "modified":doc.filter(|d|p.documents().is_unsaved(d.id)).map(|_|true)})
            })
            .collect::<Vec<_>>();
        Ok(json!({"total":matching.len(),"offset":offset,"files":files}))
    })
}

pub(in super::super) fn resolve(p: &Project, given: &str) -> ToolResult<FileEntry> {
    Part.require(p)?;
    if given.trim().is_empty() {
        return Err(ToolError::new("A file name is required. Use list_gparams to see them."));
    }
    let wanted = given.trim().rsplit(['/', '\\']).next().unwrap_or_default().to_lowercase();
    let base = wanted.strip_suffix(".dcx").unwrap_or(&wanted);
    let (name, ext) = base
        .rsplit_once('.')
        .filter(|(_, e)| matches!(*e, "gparam" | "gparambnd"))
        .map_or((base, None), |(n, e)| (n, Some(e)));
    let matches = gparam_core::list(p)?
        .iter()
        .filter(|f| f.name.to_lowercase() == name && ext.is_none_or(|e| f.extension.eq_ignore_ascii_case(e)))
        .collect::<Vec<_>>();
    match matches.as_slice() {
        [file] => Ok((*file).clone()),
        [] => {
            Err(ToolError::new(format!("Graphics param file '{given}' not found. Use list_gparams to see the names.")))
        }
        more => {
            let names = more.iter().map(|f| format!("{}.{}", f.name, f.extension)).collect::<Vec<_>>().join(", ");
            Err(ToolError::new(format!("'{given}' matches {} files; add the extension: {names}", more.len())))
        }
    }
}

struct File(ProjectId, DocId);
impl File {
    fn load(c: &ToolCall) -> ToolResult<Self> {
        let (project, file) = c.read(|p| Ok((p.id, resolve(p, c.text("file"))?)))?;
        let doc = gparam_core::open(&TaskContext::detached(c.host(), Some(project)), &file.path)
            .map_err(|_| ToolError::new(format!("{} could not be read. Check the Smithbox log.", file.name)))?;
        Ok(Self(project, doc))
    }
    fn doc<'a>(&self, p: &'a Project) -> ToolResult<&'a GparamDoc> {
        current(p, self.0)?;
        Part.require(p)?;
        p.parts
            .get::<GparamFiles>()?
            .doc(self.1)
            .ok_or_else(|| ToolError::new("The graphics param was closed. Try again."))
    }
}

fn group<'a>(doc: &'a GparamDoc, given: &str) -> ToolResult<(u32, &'a Group)> {
    let name = given.trim();
    let lower = name.to_lowercase();
    let all = || doc.groups().iter().filter_map(|&id| Some((id, doc.group(id)?)));
    all()
        .find(|(_, g)| g.key.to_lowercase() == lower)
        .or_else(|| all().find(|(_, g)| g.name.to_lowercase() == lower))
        .ok_or_else(|| {
            let keys = all().map(|(_, g)| g.key.as_str()).collect::<Vec<_>>().join(", ");
            ToolError::new(format!("The file has no group '{name}'. Groups: {keys}."))
        })
}

fn field<'a>(doc: &'a GparamDoc, group: &Group, given: &str) -> ToolResult<(u32, &'a Field)> {
    let name = given.trim();
    let lower = name.to_lowercase();
    let all = || group.fields.iter().filter_map(|&id| Some((id, doc.field(id)?)));
    all()
        .find(|(_, f)| f.key.to_lowercase() == lower)
        .or_else(|| all().find(|(_, f)| f.name.to_lowercase() == lower))
        .ok_or_else(|| {
            ToolError::new(format!(
                "{} has no field '{name}'. Use get_gparam with the group to see its fields.",
                group.key
            ))
        })
}

fn label<'a>(key: &str, name: &'a str) -> Option<&'a str> {
    (!name.trim().is_empty() && name != key).then_some(name)
}

fn get_gparam(c: &ToolCall) -> ToolResult<Value> {
    let opened = File::load(c)?;
    c.read(|p|{
        let doc=opened.doc(p)?;
        let file=&doc.file.name;
        let Some(given)=c.trimmed("group") else{
            let groups=doc.groups().iter().filter_map(|&id|doc.group(id)).map(|g|json!({
                "key":g.key,"name":label(&g.key,&g.name),"fields":g.fields.len()
            })).collect::<Vec<_>>();
            return Ok(json!({"file":file,"groups":groups}))
        };
        let (_,group)=group(doc,given)?;
        let filter=c.trimmed("fieldFilter").map(str::to_lowercase);
        let mut fields=vec![];
        for &id in &group.fields{
            let Some(f)=doc.field(id) else{continue};
            if filter.as_ref().is_some_and(|q|!f.key.to_lowercase().contains(q)&&!f.name.to_lowercase().contains(q)){continue}
            let values=doc.rows(id).take(64).map(|(_,v)|json!({"id":v.id,"timeOfDay":(v.time_of_day!=0.).then_some(v.time_of_day),"value":values::format(&v.value)})).collect::<Vec<_>>();
            fields.push(json!({"key":f.key,"name":label(&f.key,&f.name),"type":values::class(f.value_type),"values":values,
                "moreValues":f.rows.len().checked_sub(64).filter(|v|*v!=0)}));
        }
        Ok(json!({"file":file,"group":group.key,"fields":fields}))
    })
}

fn select_gparam(c: &ToolCall) -> ToolResult<Value> {
    let opened = File::load(c)?;
    c.navigate(|p| {
        let doc = opened.doc(p)?;
        let mut shown = doc.file.name.clone();
        let mut selection = None;
        if let Some(name) = c.trimmed("group") {
            let (id, g) = group(doc, name)?;
            shown.push_str(&format!(" / {}", g.key));
            let field = if let Some(name) = c.trimmed("field") {
                let (i, f) = field(doc, g, name)?;
                shown.push_str(&format!(" / {}", f.key));
                Some(i)
            } else {
                None
            };
            selection = Some((id, field));
        }
        let path = doc.file.path.clone();
        let view = p.parts.get::<GparamViews>()?.active();
        GparamViews::select_file(p, view, path)?;
        if let Some((g, f)) = selection {
            GparamViews::select_group(p, view, g)?;
            if let Some(f) = f {
                GparamViews::select_field(p, view, f)?;
            }
        }
        Ok(json!({"selected":shown,"note":"Shown in the Graphics Param Editor."}))
    })
}
