//! `get_status`, `undo` and `save` (`McpProjectTools.cs`).

use std::sync::Arc;

use sb_contract::{Call, Descriptor, Project, TaskId};
use sb_core::app_host::{self, Version};
use sb_edit::Edit;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::super::access::{self, Selected};
use super::super::capture_mode::CaptureMode;
use super::super::editors::{self, EditorPart, EDITORS};
use super::super::tool::{Hints, Kind, Tool, ToolCall, ToolError, ToolResult};
use super::vanilla::refused;

pub(super) fn tools() -> Vec<Tool> {
    let status = Tool::reads(
        "get_status",
        "Get Smithbox status",
        "Smithbox version, the open project and game, which editors are available, the files with unsaved changes in \
        each, and whether edits and saving are allowed. Call this first.",
    )
    .runs(status);

    let undo = Tool::new(
        "undo",
        "Undo the last edit",
        "Undoes the last action in one editor (whoever made it: the assistant or the user). Returns the name of the \
        action that was undone. The Lua Editor keeps an undo history per script: pass script, else the script selected \
        in the Lua Editor is used.",
        Hints::DESTRUCTIVE,
    )
    .input(
        "editor",
        Kind::Text,
        "Which editor: 'params', 'text', 'map', 'gparams', 'timeacts', 'emevd', 'esd', 'lua', 'materials', \
        'behaviors', 'cutscenes', 'fx', 'havok', 'models' or 'textures'. Faces are params rows (FaceParam): undo them \
        as 'params'.",
    )
    .option(
        "script",
        Kind::Text,
        Value::Null,
        "Lua only: the script as 'binder/entry', e.g. 430000_battle/430000_battle.lua.",
    )
    .runs(undo);

    let save = Tool::new(
        "save",
        "Save the project",
        "Writes one editor's unsaved changes (or every editor's, with 'all') to the project folder, as Save does in \
        Smithbox. Some editors check before saving and can stop the save (map Save Check, time act save check, material \
        errors, Lua syntax problems); what wasn't saved is reported. Only use when the user wants the changes saved.",
        Hints::DESTRUCTIVE,
    )
    .input(
        "target",
        Kind::Text,
        "What to save: 'params', 'text', 'maps', 'gparams', 'timeacts', 'emevd', 'esd', 'lua', 'materials', \
        'behaviors', 'cutscenes', 'fx', 'havok', 'models', 'textures' or 'all' (every editor the project uses).",
    )
    .runs(save);
    vec![status, undo, save]
}

/// What `get_status` asks the project for.
type OfProject = (Arc<Descriptor>, (Map<String, Value>, Map<String, Value>), Vec<&'static str>);

fn status(call: &ToolCall) -> ToolResult<Value> {
    let shared = &call.host().shared;
    let version = shared.get::<Version>().0.clone();
    let read = |project: &Project| -> ToolResult<OfProject> {
        let groups = call.catalog.enabled_groups(shared, Some(project));
        Ok((app_host::descriptor(project)?, editors_of(project), groups))
    };
    let (descriptor, read) = match access::selected(shared) {
        Selected::None => {
            return Ok(json!({
                "smithboxVersion": version,
                "message": "No project is open. Ask the user to open or create a project in Smithbox."
            }));
        }
        Selected::Loading(descriptor) => (descriptor, None),
        Selected::Ready(_) => {
            let (descriptor, editors, groups) = call.read(read)?;
            (descriptor, Some((editors, groups)))
        }
    };
    let is_loading = read.is_none();
    let ((has_editor, unsaved), groups) =
        read.unwrap_or_else(|| (Default::default(), call.catalog.enabled_groups(shared, None)));
    let Descriptor { project_name, project_type, project_path, .. } = &*descriptor;
    let mode = shared.get::<CaptureMode>();
    Ok(json!({
        "smithboxVersion": version,
        "project": {
            "name": project_name,
            "game": project_type.to_string(),
            "projectFolder": project_path,
            "loading": is_loading
        },
        "editors": has_editor,
        "unsaved": unsaved,
        "allowEdits": access::allows_edits(shared),
        "allowSaving": access::allows_saving(shared),
        "allowFileAccess": access::allows_file_access(shared),
        "captureMode": mode.active.then(|| mode.state.name()),
        "toolGroups": groups
    }))
}

/// Whether the project has each editor, and the unsaved files of those that have any.
fn editors_of(project: &Project) -> (Map<String, Value>, Map<String, Value>) {
    let (mut has, mut unsaved) = (Map::new(), Map::new());
    for (name, _) in EDITORS {
        let part = ready_part(project, name);
        has.insert(name.to_owned(), part.is_some().into());
        let files = part.map_or_else(Vec::new, |part| editors::unsaved(project, &*part));
        if !files.is_empty() {
            unsaved.insert(name.to_owned(), files.into());
        }
    }
    (has, unsaved)
}

fn ready_part(project: &Project, name: &str) -> Option<Arc<dyn EditorPart>> {
    editors::part(&project.shared, name).filter(|part| part.require(project).is_ok())
}

fn undo(call: &ToolCall) -> ToolResult<Value> {
    let editor = editors::any_named(call.text("editor"), false)?;
    call.require_edits()?;
    call.project()?;
    let part = editors::require_part(&call.host().shared, editor)?;
    let undone = call.edit(|project| {
        part.require(project)?;
        let history = part.history(project, call)?;
        // One that is being dragged isn't in the history
        project.take_back()?;
        let next = project.steps(history).undo.into_iter().next();
        let next = next.ok_or_else(|| ToolError::new(part.nothing_to_undo()))?;
        project.undo(history).map_err(refused)?;
        Ok(next.name)
    })?;
    let unnamed = "(unnamed action)".to_owned();
    Ok(json!({ "undone": if undone.is_empty() { unnamed } else { undone } }))
}

fn save(call: &ToolCall) -> ToolResult<Value> {
    let target = editors::any_named(call.text("target"), true)?;
    let targets = match target {
        "all" => call.read(|project| {
            let names = EDITORS.iter().map(|(name, _)| *name);
            Ok(names.filter(|name| ready_part(project, name).is_some()).collect())
        })?,
        name => vec![name],
    };
    let mut results = Map::new();
    for name in targets {
        call.require_saving()?;
        call.project()?;
        let part = editors::require_part(&call.host().shared, name)?;
        results.insert(name.to_owned(), save_one(call, &*part)?.into());
    }
    Ok(results.into())
}

/// The part of a `SaveReport` that counts here.
#[derive(Deserialize)]
struct Report {
    failed: Vec<Failed>,
}

#[derive(Deserialize)]
struct Failed {
    name: String,
}

fn save_one(call: &ToolCall, part: &dyn EditorPart) -> ToolResult<String> {
    let unsaved = |project: &Project| {
        part.require(project)?;
        Ok((project.id, editors::unsaved(project, part)))
    };
    let (project, before) = call.read(|project| {
        // The user may have turned it off while this waited
        call.require_saving()?;
        unsaved(project)
    })?;
    let (changes, files) = part.words();
    if before.is_empty() {
        return Ok(format!("No unsaved {changes} changes."));
    }
    // The command that the page's button calls
    let args = json!({ "editor": part.id(), "scope": { "kind": "All" } });
    let host = call.host();
    let name = "files/save".to_owned();
    let answer = host.call(Call { name, project: Some(project), args })?;
    let task: TaskId = serde_json::from_str(&answer.into_json()?)?;
    let report = host.shared.tasks().wait(task).and_then(|answer| answer.into_json());
    // What is unsaved now doesn't tell: somebody may have gone on editing
    let failed: Vec<_> = match report {
        Ok(report) => serde_json::from_str::<Report>(&report)?.failed.into_iter().map(|file| file.name).collect(),
        Err(error) => {
            tracing::warn!(details = error.details.as_deref().unwrap_or_default(), "{error}");
            // Some may have been written before it was stopped
            let now = call.read(unsaved).map_or_else(|_| before.clone(), |(_, now)| now);
            let left: Vec<_> = before.iter().filter(|file| now.contains(file)).cloned().collect();
            if left.is_empty() {
                before.clone()
            } else {
                left
            }
        }
    };
    Ok(match failed.is_empty() {
        true => format!("Saved {} {files}.", before.len()),
        false => part.not_saved(&failed),
    })
}
