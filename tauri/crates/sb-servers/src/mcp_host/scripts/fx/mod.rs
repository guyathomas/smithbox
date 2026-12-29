//! Use the FX Editor's live bank and current view for all effect formats.
//! The expensive index and usage scans run outside the project turn.
mod catalog;
mod tree;
mod values;

use super::super::{
    source::{change_at, current, Group},
    tools::vanilla::refused,
    EditorPart, Hints, Kind, Tool, ToolCall, ToolError, ToolResult,
};
use ed_fx::{
    core::{self, FxBank, FxEntry},
    edits::{self, FxChange, FxLookups, FxReferences, FxStep},
    ui_list::{self, FxViews},
};
use sb_contract::{DocId, HistoryId, Project, ProjectId, Registry, TaskContext, VanillaStatus};
use sb_edit::Edit;
use sb_fxmodel::fx_model::{
    FxAction, FxContent, FxEffect, FxExpression, FxExpressionKind, FxNode, FxValue, FxValueKind, ItemId,
};
use serde_json::{json, Value};
use std::{collections::HashSet, sync::Arc};
use tree::{get_effect, get_effect_action};
use values::set_effect_values;

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("fx", catalog::tools).register(r);
}

struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "fx"
    }
    fn id(&self) -> &'static str {
        core::EDITOR
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        view(p).map(|_| ())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        Ok(edits::history(view(p)?))
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("effect", "effect binder(s)")
    }
}

fn bank(p: &Project) -> ToolResult<&FxBank> {
    p.parts.get::<FxBank>().map_err(|_| ToolError::new("The FX Editor is not enabled for this project."))
}
fn view(p: &Project) -> ToolResult<u32> {
    bank(p)?;
    p.parts
        .get::<FxViews>()
        .and_then(|views| views.active())
        .map_err(|_| ToolError::new("The FX Editor has no open view."))
}

fn indexed(c: &ToolCall) -> ToolResult<ProjectId> {
    let (project, ready) = c.read(|p| {
        view(p)?;
        Ok((p.id, bank(p)?.is_indexed()))
    })?;
    if !ready {
        c.progress("Indexing the effects", None);
        ui_list::index(&TaskContext::detached(c.host(), Some(project)))?;
    }
    Ok(project)
}

struct Target {
    project: ProjectId,
    doc: DocId,
    id: i32,
    revision: u32,
}

impl Target {
    fn open(c: &ToolCall) -> ToolResult<Self> {
        let project = indexed(c)?;
        let id = c.integer("id");
        let target = c.read_at(project, |p| {
            let bank = bank(p)?;
            let entry = bank.get(id).ok_or_else(|| {
                let mut ids = bank.effects().map(FxEntry::effect_id).collect::<Vec<_>>();
                ids.sort_by_key(|other| other.abs_diff(id));
                ids.truncate(8);
                ids.sort_unstable();
                let nearby = ids.iter().map(i32::to_string).collect::<Vec<_>>().join(", ");
                ToolError::new(format!("No effect {id}. Nearby IDs: {nearby}."))
            })?;
            Ok(Self { project, doc: entry.id(), id, revision: entry.revision() })
        })?;
        core::load_effect(&TaskContext::detached(c.host(), Some(project)), target.doc)
            .map_err(|_| ToolError::new(format!("Effect {id} could not be read. Check the Smithbox log.")))?;
        Ok(target)
    }
    fn get<'a>(&self, p: &'a Project) -> ToolResult<(&'a FxEntry, &'a FxEffect)> {
        current(p, self.project)?;
        view(p)?;
        let entry = bank(p)?.get(self.id).filter(|entry| entry.id() == self.doc && entry.revision() == self.revision);
        entry
            .and_then(|e| Some((e, e.effect()?.as_ref())))
            .ok_or_else(|| ToolError::new("This effect changed. Read it again before continuing."))
    }
}

fn list_effects(c: &ToolCall) -> ToolResult<Value> {
    let project = indexed(c)?;
    let filter = c.text("filter").trim().to_lowercase();
    let changed = c.flag("changedOnly") == Some(true);
    let offset = c.integer("offset");
    c.read_at(project,|p|{
        view(p)?;
        let b=bank(p)?;
        let effects=b.effects().filter(|e|!changed||b.vanilla_of(e)!=VanillaStatus::Unchanged)
            .filter(|e|filter.is_empty()||e.effect_id().to_string().contains(&filter)||e.alias().to_lowercase().contains(&filter))
            .collect::<Vec<_>>();
        let page=effects.iter().skip(offset.max(0) as usize).take(c.limit("limit",1000)).map(|e|{
            let mut seen=HashSet::new();
            let binders=b.versions_of(e).flat_map(|v|v.binders()).map(|v|v.binder.name.as_str()).filter(|s|seen.insert(*s)).collect::<Vec<_>>();
            let modified=b.versions_of(e).any(|v|p.documents().is_unsaved(v.id()));
            let state=match b.vanilla_of(e){
                VanillaStatus::Modified=>Some("Modified"),
                VanillaStatus::Added=>Some("Added"),
                _=>None,
            };
            json!({"id":e.effect_id(),"name":(!e.alias().is_empty()).then_some(e.alias()),"binders":binders,"modified":modified.then_some(true),"status":state})
        }).collect::<Vec<_>>();
        Ok(json!({"total":effects.len(),"format":b.format().format(),"offset":offset,"effects":page}))
    })
}

fn select_effect(c: &ToolCall) -> ToolResult<Value> {
    let project = indexed(c)?;
    let id = c.integer("id");
    c.navigate(|p| {
        current(p, project)?;
        let active = view(p)?;
        if bank(p)?.get(id).is_none() {
            return Err(ToolError::new(format!("No effect {id}. Use list_effects.")));
        }
        if !FxViews::shown(p, active)?.is_some_and(|e| e.effect_id() == id) {
            FxViews::jump(p, active, id)
                .map_err(|_| ToolError::new(format!("Effect {id} could not be opened. Check the Smithbox log.")))?;
        }
        Ok(json!({"selected":id,"note":"Shown in the FX Editor."}))
    })
}

fn find_effect_uses(c: &ToolCall) -> ToolResult<Value> {
    let project = indexed(c)?;
    let id = c.integer("id");
    if !c.read_at(project, |p| Ok(FxLookups::of(p).is_some()))? {
        c.progress("Scanning the effects", None);
        edits::scan(&TaskContext::detached(c.host(), Some(project)))?;
    }
    c.navigate(|p|{
        current(p,project)?;
        view(p)?;
        if FxLookups::of(p).is_none(){return Err(ToolError::new("The effects were reloaded during the scan. Try again."));}
        let doc=bank(p)?.get(id).map(FxEntry::id);
        let starts=doc.map(|doc|edits::starts(p,doc)).transpose()?.unwrap_or_default();
        let callers=edits::started_by(p,id)?;
        let params=edits::param_uses(p,&[id])?.map(|rows|rows.into_iter().map(|r|
            json!({"param":r.param,"row":r.row,"name":r.row_name,"field":r.field})).collect::<Vec<_>>());
        let external=FxReferences::scan_info(p)?.map(|_|FxReferences::uses(p,id)).transpose()?.map(|uses|uses.into_iter().map(|u|
            json!({"kind":u.kind,"source":u.source,"label":u.label})).collect::<Vec<_>>());
        Ok(json!({"id":id,"exists":doc.is_some(),"starts":starts,"startedBy":callers,"paramRows":params,"timeActsAndMaps":external,
            "note":external.is_none().then_some("Time act and map uses need the FX Editor's reference scan (Usage tool).")}))
    })
}
