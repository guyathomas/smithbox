//! MCP uses the numbers stored by MQB. Resolve them within the requested
//! cut and use the editor's stable identities for selection and history.
mod catalog;
mod edit;
mod parameters;
mod read;
use super::super::{
    source::{change_at, components, current, vector, Group},
    tools::vanilla::refused,
    EditorPart, Hints, Kind, Tool, ToolCall, ToolError, ToolResult,
};
use ed_cutscene::core::{
    bank::{self, Cutscene, CutsceneBank},
    events,
    meta::Meta,
    resource_types, Content, Cut, Event, Link,
};
use ed_cutscene::ui::{type_name, CutsceneViews};
use edit::{delete_cutscene_event, duplicate_cutscene_event, set_cutscene_event, set_cutscene_resource};
use read::{get_cutscene, get_cutscene_event, list_cutscenes, select_cutscene};
use sb_contract::{DocId, HistoryId, Project, ProjectId, Registry, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_scripts::mqb;
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("cutscenes", catalog::tools).register(r);
}

struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "cutscenes"
    }
    fn id(&self) -> &'static str {
        "cutscene"
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        view(p).map(|_| ())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        Ok(bank::history(view(p)?))
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("cutscene", "cutscene file(s)")
    }
}

fn disabled() -> ToolError {
    ToolError::new("The Cutscene Editor is not enabled for this project.")
}
fn bank(p: &Project) -> ToolResult<&CutsceneBank> {
    p.parts.get::<CutsceneBank>().map_err(|_| disabled())
}
fn view(p: &Project) -> ToolResult<u32> {
    bank(p)?;
    let views = p.parts.get::<CutsceneViews>().map_err(|_| disabled())?;
    let active = views.active();
    views.get(active).map_err(|_| ToolError::new("The Cutscene Editor has no open view."))?;
    Ok(active)
}

struct File {
    project: ProjectId,
    doc: DocId,
    name: String,
}

impl File {
    fn open(c: &ToolCall) -> ToolResult<Self> {
        let name = c
            .trimmed("file")
            .ok_or_else(|| ToolError::new("A cutscene name is required. Use list_cutscenes to see them."))?;
        let file = c.read(|p| {
            view(p)?;
            let bank = bank(p)?;
            let scene = bank
                .find(name)
                .or_else(|| bank.cutscenes().find(|s| !s.is_new() && s.path.as_str().eq_ignore_ascii_case(name)))
                .ok_or_else(|| {
                    let near = bank
                        .cutscenes()
                        .filter(|s| s.name.to_lowercase().contains(&name.to_lowercase()))
                        .take(20)
                        .map(|s| s.name.as_str())
                        .collect::<Vec<_>>();
                    let help = if near.is_empty() {
                        "Use list_cutscenes.".to_string()
                    } else {
                        format!("Similar: {}.", near.join(", "))
                    };
                    ToolError::new(format!("No cutscene '{name}'. {help}"))
                })?;
            Ok(Self { project: p.id, doc: scene.doc, name: scene.name.clone() })
        })?;
        let cx = TaskContext::detached(c.host(), Some(file.project));
        bank::open(&cx, file.doc)
            .map_err(|e| ToolError::new(format!("{} could not be read: {}.", file.name, e.message)))?;
        Ok(file)
    }

    fn scene<'a>(&self, p: &'a Project) -> ToolResult<&'a Cutscene> {
        current(p, self.project)?;
        bank(p)?
            .find(&self.name)
            .filter(|f| f.doc == self.doc)
            .ok_or_else(|| ToolError::new("The cutscene was renamed or removed. Try again."))
    }

    fn read(
        &self,
        c: &ToolCall,
        run: impl FnOnce(&Project, &Content, &Meta) -> ToolResult<Value>,
    ) -> ToolResult<Value> {
        c.read_at(self.project, |p| {
            self.scene(p)?;
            let bank = bank(p)?;
            run(p, bank.content(self.doc)?, &bank.meta)
        })
    }

    fn cut(&self, c: &ToolCall, data: &Content) -> ToolResult<usize> {
        let text = c
            .trimmed("cut")
            .ok_or_else(|| ToolError::new("A cut (index or name) is required. Use get_cutscene to see them."))?;
        locate(text, data.cuts.iter().map(|cut| cut.name.as_str())).ok_or_else(|| {
            let choices =
                data.cuts.iter().enumerate().map(|(i, cut)| format!("{i} {}", cut.name)).collect::<Vec<_>>().join(", ");
            ToolError::new(format!("{} has no cut '{text}'. Cuts: {choices}.", self.name))
        })
    }
}

fn locate<'a>(name: &str, mut entries: impl ExactSizeIterator<Item = &'a str>) -> Option<usize> {
    let length = entries.len();
    entries.position(|n| n.eq_ignore_ascii_case(name)).or_else(|| name.parse().ok().filter(|&i| i < length))
}

fn event(cut: &Cut, id: i32) -> ToolResult<(usize, &Event)> {
    cut.timelines
        .iter()
        .enumerate()
        .find_map(|(t, line)| line.events.iter().find(|e| e.data.id == id).map(|e| (t, &**e)))
        .ok_or_else(|| {
            ToolError::new(format!("Cut {} has no event {id}. Use get_cutscene with the cut to see them.", cut.name))
        })
}
fn resource_name<'a>(data: &'a Content, e: &Event) -> &'a str {
    data.resource_of(e).map_or("", |r| &r.data.name)
}
