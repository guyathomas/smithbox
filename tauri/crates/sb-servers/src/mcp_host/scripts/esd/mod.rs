//! Talk, menu, character and event state machines in the live ESD Editor.
mod catalog;
mod edit;
mod read;
mod reference;
mod report;
mod structure;

use super::super::{
    source::{change_at, current, Group},
    tools::vanilla::refused,
    Checked, EditorPart, Hints, Issue, Kind, Resource, Tool, ToolCall, ToolError, ToolResult,
};
use ed_esd::{
    esd_core::{
        bank::{self, Container, EsdBank, EsdFile, Origin},
        catalog::KindCatalog,
        checks,
        expr::Expr,
        expr_text,
        layout::{machine_label, sub_machine},
        structure_edit as structure_ops, CommandId, ConditionId, EsdModel, Machine, ScriptKind, State, StateId,
    },
    ui::{EsdViews, Roles},
};
use edit::{set_esd_command_args, set_esd_condition};
use read::{get_esd, list_esd_files, select_esd_state};
use reference::esd_functions;
use sb_contract::{DocId, HistoryId, Project, ProjectId, Registry, TaskContext};
use sb_edit::Edit;
use serde_json::{json, Value};
use std::sync::Arc;
use structure::{add_esd_machine, add_esd_state, delete_esd_machine, delete_esd_state};

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("esd", catalog::tools).reference(catalog::resources).register(r);
}

struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "esd"
    }
    fn id(&self) -> &'static str {
        "esd"
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        bank(p).map(|_| ())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        Ok(bank::history(view(p)?))
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("ESD", "ESD file(s)")
    }
    fn check(&self, c: &ToolCall) -> ToolResult<Checked> {
        report::check(c)
    }
    fn compare(&self, c: &ToolCall) -> ToolResult<Value> {
        report::compare(c)
    }
}

fn view(p: &Project) -> ToolResult<u32> {
    let views = p.parts.get::<EsdViews>()?;
    let active = views.active();
    views.get(active).map_err(|_| ToolError::new("The ESD Editor has no open view."))?;
    Ok(active)
}
fn bank(p: &Project) -> ToolResult<&EsdBank> {
    let bank =
        p.parts.get::<EsdBank>().map_err(|_| ToolError::new("The ESD Editor is not enabled for this project."))?;
    view(p)?;
    Ok(bank)
}
fn dirty(p: &Project, container: &Container) -> bool {
    container.is_reverting || p.documents().is_unsaved(container.doc)
}

struct File {
    project: ProjectId,
    doc: DocId,
}
impl File {
    fn open(c: &ToolCall) -> ToolResult<Self> {
        let given = c
            .trimmed("file")
            .ok_or_else(|| ToolError::new("A file name is required. Use list_esd_files to see them."))?;
        let mut name = given.rsplit(['\\', '/']).next().unwrap_or_default().to_ascii_lowercase();
        if name.ends_with(".dcx") {
            name.truncate(name.len() - 4);
        }
        let open = c.read(|p| {
            let bank = bank(p)?;
            let container = bank
                .find(&name)
                .or_else(|| bank.containers().find(|f| f.name.eq_ignore_ascii_case(&name)))
                .ok_or_else(|| {
                    ToolError::new(format!("ESD file '{given}' not found. Use list_esd_files to see the names."))
                })?;
            Ok(Self { project: p.id, doc: container.doc })
        })?;
        let cx = TaskContext::detached(c.host(), Some(open.project));
        bank::open(&cx, open.doc).map_err(|e| ToolError::new(format!("{name} could not be read: {}.", e.message)))?;
        Ok(open)
    }

    fn get<'a>(&self, c: &ToolCall, p: &'a Project) -> ToolResult<At<'a>> {
        current(p, self.project)?;
        let bank = bank(p)?;
        let container = bank.container(self.doc)?;
        let mut files = bank.files_of(container);
        if container.files().is_empty() {
            return Err(ToolError::new(format!("{} holds no ESDs.", container.name)));
        }
        let file = if let Some(name) = c.trimmed("esd") {
            files.find(|f| {
                f.name.eq_ignore_ascii_case(name)
                    || f.entry_name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
        } else {
            files.next()
        }
        .ok_or_else(|| {
            let names = bank.files_of(container).take(30).map(|f| f.name.as_str()).collect::<Vec<_>>().join(", ");
            ToolError::new(format!("{} has no ESD '{}'. ESDs: {names}.", container.name, c.text("esd")))
        })?;
        let model = file
            .content
            .as_deref()
            .map_err(|e| ToolError::new(format!("{} could not be read: {}.", file.name, e.message)))?;
        Ok(At { container, file, model, roles: Roles::new(p, file)? })
    }
}

struct At<'a> {
    container: &'a Container,
    file: &'a EsdFile,
    model: &'a EsdModel,
    roles: Roles<'a>,
}
impl<'a> At<'a> {
    fn machine(&self, given: &str) -> ToolResult<(i64, &'a Machine)> {
        let m = given.trim();
        if m.is_empty() {
            return Err(ToolError::new("A machine ID is required. Use get_esd without machine to see them."));
        }
        let machines = self.model.machines();
        let id = machines.keys().copied().find(|id| machine_label(*id) == m).or_else(|| m.parse::<i64>().ok());
        id.and_then(|id| self.model.machine(id).map(|states| (id, states))).ok_or_else(|| {
            let mut keys: Vec<_> = machines.keys().copied().collect();
            keys.sort_unstable();
            let names = keys.into_iter().take(40).map(machine_label).collect::<Vec<_>>().join(", ");
            ToolError::new(format!("{} has no machine '{m}'. Machines: {names}.", self.file.name))
        })
    }
}
fn state(machine: i64, states: &Machine, id: i64) -> ToolResult<StateId> {
    states
        .get(&id)
        .copied()
        .ok_or_else(|| ToolError::new(format!("Machine {} has no state {id}.", machine_label(machine))))
}

fn expression(cat: Option<&KindCatalog>, code: &[u8]) -> String {
    match Expr::decode(code) {
        Some(expr) => expr_text::format(&expr, cat, None),
        None => format!("hex:{}", code.iter().map(|b| format!("{b:02X}")).collect::<String>()),
    }
}

fn change(c: &ToolCall, run: impl FnOnce(&mut Project, &File, u32) -> ToolResult<Value>) -> ToolResult<Value> {
    c.require_edits()?;
    let open = File::open(c)?;
    change_at(c, open.project, |p| run(p, &open, view(p)?))
}
