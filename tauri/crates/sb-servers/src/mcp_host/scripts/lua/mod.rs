//! Text editing, selection and checks on the live Lua editor bank. None
//! of these tools evaluates the scripts.
mod catalog;
mod edit;
mod read;
mod report;

use super::super::{
    source::{change_at, current, status, Group},
    tools::vanilla::refused,
    Checked, EditorPart, Hints, Issue, Kind, Tool, ToolCall, ToolError, ToolResult,
};
use ed_lua::editor::{self, Container, LuaBank, LuaText, LuaView, Origin, Script};
use edit::{replace_lua_text, select_lua_script, set_lua_script};
use read::{get_lua_script, list_lua_files, list_lua_scripts, search_lua};
use sb_contract::{DocId, HistoryId, Project, ProjectId, Registry, TaskContext};
use sb_edit::Edit;
use sb_settings::Localization;
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("lua", catalog::tools).register(r);
}

const HISTORY: HistoryId = HistoryId { editor: "lua", view: 0 };

struct Part;

impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "lua"
    }
    fn id(&self) -> &'static str {
        "lua"
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        bank(p).map(|_| ())
    }
    fn history(&self, _: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        Ok(HISTORY)
    }
    fn undo(&self, c: &ToolCall) -> ToolResult<String> {
        edit::undo(c)
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("Lua", "Lua binder(s)")
    }
    fn not_saved(&self, files: &[String]) -> String {
        format!("Not saved: {}. A script with a syntax problem, an incomplete decompile or a character Shift-JIS can't hold is refused (get_lua_script shows saveProblem).",files.join(", "))
    }
    fn check(&self, c: &ToolCall) -> ToolResult<Checked> {
        report::check(c)
    }
    fn compare(&self, c: &ToolCall) -> ToolResult<Value> {
        report::compare(c)
    }
}

fn bank(p: &Project) -> ToolResult<&LuaBank> {
    if !sb_core::app_host::descriptor(p)?.enable_lua_editor {
        return Err(ToolError::new(
            "The Lua Editor is not enabled for this project (it supports Lua games such as ER and NR).",
        ));
    }
    p.parts.get::<LuaBank>().map_err(|_| ToolError::new("The Lua scripts are not loaded yet. Try again in a moment."))
}

struct File {
    project: ProjectId,
    doc: DocId,
}

impl File {
    fn open(c: &ToolCall, given: &str) -> ToolResult<Self> {
        if given.trim().is_empty() {
            return Err(ToolError::new(
                "A binder name is required (e.g. 430000_battle). Use list_lua_files to see them.",
            ));
        }
        let mut name = given.trim().rsplit(['\\', '/']).next().unwrap_or_default().to_ascii_lowercase();
        for suffix in [".dcx", ".luabnd"] {
            if name.ends_with(suffix) {
                name.truncate(name.len() - suffix.len());
            }
        }
        let (project, doc) = c.read(|p| {
            let container = bank(p)?.find(&name).ok_or_else(|| {
                ToolError::new(format!("Lua binder '{given}' not found. Use list_lua_files to see the names."))
            })?;
            Ok((p.id, container.doc))
        })?;
        let cx = TaskContext::detached(c.host(), Some(project));
        editor::open(&cx, doc).map_err(|e| ToolError::new(format!("{name} could not be read: {}.", e.message)))?;
        Ok(Self { project, doc })
    }
    fn required(c: &ToolCall) -> ToolResult<Self> {
        Self::open(c, c.text("file"))
    }
    fn script(&self, c: &ToolCall, entry: Option<&str>) -> ToolResult<Target> {
        c.read_at(self.project, |p| {
            let bank = bank(p)?;
            let file = bank.container(self.doc)?;
            let mut scripts = bank.scripts_of(file);
            if file.scripts().is_empty() {
                return Err(ToolError::new(format!("{} holds no scripts.", file.name)));
            }
            let script = if let Some(name) = entry.map(str::trim).filter(|n| !n.is_empty()) {
                scripts
                    .find(|s| s.entry_name.eq_ignore_ascii_case(name))
                    .or_else(|| {
                        bank.scripts_of(file).find(|s| {
                            s.entry_name.rsplit_once('.').is_some_and(|(stem, _)| stem.eq_ignore_ascii_case(name))
                        })
                    })
                    .ok_or_else(|| {
                        let names = bank
                            .scripts_of(file)
                            .take(30)
                            .map(|s| s.entry_name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        ToolError::new(format!("{} has no script '{name}'. Scripts: {names}", file.name))
                    })?
            } else {
                bank.script(file.scripts()[0])?
            };
            Ok(Target::new(p, file, script))
        })
    }
}

struct Target {
    project: ProjectId,
    id: u32,
    file: String,
    entry: String,
}
impl Target {
    fn new(p: &Project, file: &Container, script: &Script) -> Self {
        Self { project: p.id, id: script.id, file: file.name.clone(), entry: script.entry_name.clone() }
    }
    fn required(c: &ToolCall) -> ToolResult<Self> {
        File::required(c)?.script(c, c.given("entry"))
    }
    fn key(&self) -> String {
        format!("{}|{}", self.file, self.entry)
    }
    fn load(&self, c: &ToolCall) -> ToolResult<Arc<LuaText>> {
        let cx = TaskContext::detached(c.host(), Some(self.project));
        editor::read_text(&cx, self.id)
            .map_err(|e| ToolError::new(format!("{} could not be decompiled: {}.", self.key(), e.message)))
    }
}
