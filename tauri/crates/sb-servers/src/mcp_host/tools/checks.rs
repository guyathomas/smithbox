//! `run_checks` (`McpCheckTools.cs`): each editor's own problem checks, the ones that its save or its Problems tool runs.

use serde_json::{json, Value};

use super::super::editors::{self, Checked, IssueSeverity};
use super::super::tool::{Kind, Tool, ToolCall, ToolError, ToolResult};

const MAX_ISSUES: usize = 300;

pub(super) fn tool() -> Tool {
    Tool::reads(
        "run_checks",
        "Run an editor's checks",
        "Runs an editor's own problem checks (the ones Smithbox runs before saving, or in its Problems tool) and returns \
        the issues found. Editors: maps (loaded maps; broken references, duplicate names and entity IDs, missing param \
        rows), timeacts (time acts with unsaved changes), emevd, esd, materials, lua (syntax and characters that can't \
        be saved), behaviors (one graph). Scope: give 'file' for one file, or leave it out for every file with unsaved \
        changes (maps: every loaded map). Run it after editing, before save.",
    )
    .input("editor", Kind::Text, "Editor: maps, timeacts, emevd, esd, materials, lua or behaviors.")
    .option(
        "file",
        Kind::Text,
        Value::Null,
        "Optional: one file. maps: a loaded map ID; timeacts: a source (c0000); emevd: a file (m10_00_00_00, \
        common_func); esd: a file (t000001 or a talk binder); materials: a material name; lua: a binder (c0000 or a \
        goal ID); behaviors: the behavior binder (c0000), with 'graph' for the graph inside.",
    )
    .option(
        "graph",
        Kind::Text,
        Value::Null,
        "behaviors only: the graph's file name inside the binder, as list_behavior_graphs gives it.",
    )
    .runs(run_checks)
}

const WITH_CHECKS: [&str; 7] = ["maps", "timeacts", "emevd", "esd", "materials", "lua", "behaviors"];

fn run_checks(call: &ToolCall) -> ToolResult<Value> {
    call.project()?;
    let given = call.text("editor");
    let name = given.trim().to_lowercase();
    if matches!(name.as_str(), "params" | "text" | "gparams") {
        return Err(editors::no_checks(&name));
    }
    let Some(editor) = editors::named(given, &WITH_CHECKS) else {
        let text = format!("Unknown editor '{given}'. Use maps, timeacts, emevd, esd, materials, lua or behaviors.");
        return Err(ToolError::new(text));
    };
    let Checked { files, issues } = editors::require_part(&call.host().shared, editor)?.check(call)?;
    let errors = issues.iter().filter(|issue| issue.severity == IssueSeverity::Error).count();
    let warnings = issues.iter().filter(|issue| issue.severity == IssueSeverity::Warning).count();
    let shown = issues.iter().take(MAX_ISSUES).map(|issue| {
        json!({
            "severity": issue.severity,
            "file": issue.file,
            "location": issue.location,
            "kind": issue.kind,
            "message": issue.message
        })
    });
    let nothing = "Nothing to check: no file was given and none has unsaved changes.";
    Ok(json!({
        "editor": name,
        "checked": files,
        "errors": errors,
        "warnings": warnings,
        "issues": shown.collect::<Vec<_>>(),
        "truncated": (issues.len() > MAX_ISSUES).then_some(true),
        "message": files.is_empty().then_some(nothing)
    }))
}
