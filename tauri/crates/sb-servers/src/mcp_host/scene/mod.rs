//! MCP reads and grouped edits on live MSBs and FLVERs. Captures use
//! the renderer's editor-owned viewports and their lease lifetime.
mod fields;
mod maps;
mod models;
mod views;

use super::{
    source::{self, change, change_at, current, Group},
    tools::vanilla::refused,
    Checked, EditorPart, Hints, Issue, IssueSeverity, Kind, Tool, ToolCall, ToolError, ToolResult,
};
use sb_contract::{DocId, HistoryId, Project, ProjectId, Registry, TaskContext};
use sb_fields::{FieldPath, Value as Plain};
use serde_json::{json, Value};
use std::{collections::HashSet, sync::Arc};

pub fn register(r: &mut Registry) {
    maps::register(r);
    models::register(r);
    views::register(r);
}
