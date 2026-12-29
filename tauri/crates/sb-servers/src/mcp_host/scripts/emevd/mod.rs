//! Event-script tools use the same catalogue, documents and structural edits as the editor.
mod args;
mod catalog;
mod edit;
mod read;
mod report;
mod structure;

use super::super::{
    source::{change_at, current, Group},
    tools::vanilla::{listed, refused},
    Checked, EditorPart, Hints, Issue, Kind, Resource, Tool, ToolCall, ToolError, ToolResult,
};
use ed_emevd::{
    emevd_core::{self as core, Content, EmevdData, EventDoc, EventEdit, EventFile, Layouts, Line},
    ui::{self, EmevdViews},
};
use edit::{add_emevd_event, delete_emevd_event, set_emevd_args};
use read::{emevd_instructions, get_emevd_event, list_emevd_events, list_emevd_files, select_emevd_event};
use sb_contract::{HistoryId, Project, ProjectId, Registry, TaskContext};
use sb_edit::Edit;
use sb_scripts::emevd::{ArgType, ArgValue, DecodedArg, EmevdCatalog, Event, RestBehaviorType};
use serde_json::{json, Value};
use std::sync::Arc;
use structure::{delete_emevd_instruction, insert_emevd_instruction};

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("emevd", catalog::tools).reference(catalog::resources).register(r);
}

struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "emevd"
    }
    fn id(&self) -> &'static str {
        "emevd"
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        data(p).map(|_| ())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        history(p)
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("EMEVD", "event script file(s)")
    }
    fn check(&self, c: &ToolCall) -> ToolResult<Checked> {
        report::check(c)
    }
    fn compare(&self, c: &ToolCall) -> ToolResult<Value> {
        report::compare(c)
    }
}

fn history(p: &Project) -> ToolResult<HistoryId> {
    let views = p.parts.get::<EmevdViews>()?;
    let view = views.active();
    views.get(view).map_err(|_| ToolError::new("The EMEVD Editor has no open view."))?;
    Ok(HistoryId { editor: "emevd", view })
}

fn data(p: &Project) -> ToolResult<&EmevdData> {
    let bank = EmevdData::of(p).map_err(|_| ToolError::new("The EMEVD Editor is not enabled for this project."))?;
    history(p)?;
    Ok(bank)
}

struct File {
    project: ProjectId,
    id: u32,
}

impl File {
    fn required(c: &ToolCall) -> ToolResult<Self> {
        Self::open(c, c.text("file"))
    }
    fn open(c: &ToolCall, given: &str) -> ToolResult<Self> {
        if given.trim().is_empty() {
            return Err(ToolError::new(
                "A file name is required (e.g. m10_00_00_00). Use list_emevd_files to see them.",
            ));
        }
        let mut name = given.trim().rsplit(['\\', '/']).next().unwrap_or_default().to_ascii_lowercase();
        for suffix in [".dcx", ".emevd"] {
            if name.ends_with(suffix) {
                name.truncate(name.len() - suffix.len());
            }
        }
        let open = c.read(|p| {
            let file = data(p)?.file_named(&name).ok_or_else(|| {
                ToolError::new(format!("Event script file '{given}' not found. Use list_emevd_files to see the names."))
            })?;
            Ok(Self { project: p.id, id: file.id })
        })?;
        let cx = TaskContext::detached(c.host(), Some(open.project));
        core::read_file(&cx, open.id).map_err(refused)?;
        Ok(open)
    }
    fn get<'a>(&self, p: &'a Project) -> ToolResult<Opened<'a>> {
        current(p, self.project)?;
        let data = data(p)?;
        let file = data.file(self.id)?;
        let content =
            file.read().map_err(|e| ToolError::new(format!("{} could not be read: {}.", file.name, e.message)))?;
        Ok(Opened { data, file, content })
    }
}

struct Opened<'a> {
    data: &'a EmevdData,
    file: &'a EventFile,
    content: &'a Content,
}

impl<'a> Opened<'a> {
    fn event(&self, id: i64) -> ToolResult<&'a EventDoc> {
        self.content.with_id(id).ok_or_else(|| {
            ToolError::new(format!("{} has no event {id}. Use list_emevd_events to see them.", self.file.name))
        })
    }
}

fn key(catalog: &EmevdCatalog, given: &str) -> ToolResult<(i32, i32)> {
    let given = given.trim();
    if let Some((bank, id)) = given.strip_suffix(']').and_then(|s| s.split_once('[')) {
        if let (Ok(b), Ok(i)) = (bank.trim().parse(), id.trim().parse()) {
            return Ok((b, i));
        }
    }
    catalog
        .classes
        .values()
        .flat_map(|cls| cls.instructions.values())
        .find(|def| def.name.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(given)))
        .map(|def| (def.bank, def.id))
        .ok_or_else(|| {
            ToolError::new(format!("Instruction '{given}' not found; give its name or bank[id], e.g. 2003[66]."))
        })
}

fn problem(line: &Line) -> String {
    if line.def.is_none() {
        "No layout".to_owned()
    } else {
        format!("{} bytes fit no form of the layout", line.instruction.arg_data.len())
    }
}
