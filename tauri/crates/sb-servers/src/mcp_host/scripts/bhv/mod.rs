//! Armored Core VI has BHV records in place of the Havok graph. These
//! tools operate on the same stable IDs, byte fields and history as the
//! Behavior Editor.
mod catalog;
mod checks;
mod edit;
mod paths;
mod read;

use super::super::{
    source::{change, Group},
    tools::vanilla::refused,
    Checked, Hints, Issue, Kind, Tool, ToolCall, ToolError, ToolResult,
};
pub(super) use checks::check;
use ed_havok::{
    bhv_backend::{
        self as backend, labels, BhvBank, BhvBinder, BhvChange, BhvEdit, BhvField, BhvFieldType, BhvFile,
        BhvPlace as Place, BhvRecordKind as Record, BhvSelection, BhvValue,
    },
    bhv_ui,
};
use edit::*;
use paths::Location;
use read::*;
use sb_contract::{Project, Registry};
use sb_edit::Edit;
use sb_project::project_model::uses_bhv_behaviors;
use sb_scripts::bhv::Bhv;
use sb_settings::Localization;
use serde_json::{json, Value};

pub(super) fn register(r: &mut Registry) {
    Group::new("bhv", catalog::tools).when(|p| bank(p).is_ok()).register(r);
}

pub(super) fn bank(p: &Project) -> ToolResult<&BhvBank> {
    let desc = sb_core::app_host::descriptor(p)?;
    if !desc.enable_behavior_editor {
        return Err(ToolError::new("The Behavior Editor is not enabled for this project."));
    }
    if !uses_bhv_behaviors(desc.project_type) {
        return Err(ToolError::new(
            "This project's behaviors are Havok behavior graphs. Use list_behavior_files and the other behavior tools.",
        ));
    }
    p.parts
        .get::<BhvBank>()
        .map_err(|_| ToolError::new("The Behavior Editor is still loading files. Try again in a moment."))
}

fn find<'a>(p: &'a Project, c: &ToolCall) -> ToolResult<(&'a BhvBinder, &'a BhvFile)> {
    let (Some(binder), Some(file)) = (c.trimmed("binder"), c.trimmed("file")) else {
        return Err(ToolError::new("A binder and a file are required (e.g. c0200, w315.bhv). Use list_bhv_files."));
    };
    let b = bank(p)?
        .binders()
        .iter()
        .find(|b| b.name.eq_ignore_ascii_case(binder))
        .ok_or_else(|| ToolError::new(format!("No behavior binder '{binder}'. Use list_bhv_files.")))?;
    let full = format!("{file}.bhv");
    if let Some(f) = b.files().iter().find(|f| f.key().eq_ignore_ascii_case(file)) {
        return Ok((b, f));
    }
    let mut found =
        b.files().iter().filter(|f| f.name().eq_ignore_ascii_case(file) || f.name().eq_ignore_ascii_case(&full));
    let f =
        found.next().ok_or_else(|| ToolError::new(format!("{} has no file '{file}'. Use list_bhv_files.", b.name)))?;
    if found.next().is_some() {
        return Err(ToolError::new(format!("More than one file is named '{file}'. Give its full path.")));
    }
    Ok((b, f))
}

fn select_bhv(c: &ToolCall) -> ToolResult<Value> {
    c.navigate(|p| {
        let (binder, file) = find(p, c)?;
        let part = Location::new(file, c.trimmed("path").unwrap_or("file"))?;
        let reply = json!({"binder":binder.name,"file":file.name(),"shown":part.path});
        BhvSelection::jump(p, file.id, part.place)?;
        Ok(reply)
    })
}
