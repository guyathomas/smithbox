//! The MCP server: AI assistants read and edit the open project with it. Package `core-mcp-host`; how to add tools to it
//! and what differs from the C# program is in `tauri/docs/packages/core-mcp-host.md`.
//!
//! It answers MCP's Streamable HTTP on this computer only, and only while the user has turned it on. A program that starts
//! a command instead of opening an address uses the bridge, `smithbox-mcp`.

mod access;
mod capture_mode;
mod captures;
mod catalog;
pub mod data;
mod editors;
mod handler;
mod http;
mod instructions;
mod params;
mod prompts;
pub mod scene;
pub mod scripts;
mod server;
mod sessions;
mod source;
mod text;
mod tool;
mod tools;
mod turn;

use std::sync::Arc;

use sb_contract::{App, Registry, Result};
use sb_settings::Settings;
use serde::Serialize;
use ts_rs::TS;

pub use capture_mode::capture;
pub use catalog::{Resource, ToolSource, GROUPS};
pub use editors::{Checked, EditorPart, Issue, IssueSeverity, EDITORS};
pub use server::{start, Limits};
pub use tool::{Hints, Kind, Reply, Tool, ToolCall, ToolError, ToolResult};

pub fn register(r: &mut Registry) {
    r.app_query("mcp/status", status);
    r.service::<dyn EditorPart>(Arc::new(params::ParamPart));
    r.service::<dyn EditorPart>(Arc::new(text::TextPart));
    r.service::<dyn ToolSource>(Arc::new(tools::CoreTools));
    r.service::<dyn ToolSource>(Arc::new(params::ParamReferences));
}

/// What the settings page shows beside the settings `Mcp_…`. There is no event for it: ask again about once a second while
/// it is shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub running: bool,
    /// Where clients connect to, or would if it was running.
    pub url: String,
    /// Why it isn't running although it should.
    pub error: Option<String>,
    /// The program for clients that start a command. `None` when it isn't there.
    pub bridge: Option<String>,
    /// The groups whose tools exist, for the setting `Mcp_Tool_Groups`.
    pub groups: Vec<McpGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpGroup {
    /// In `Mcp_Tool_Groups`.
    pub key: String,
    pub name_key: String,
}

fn status(app: &App, (): ()) -> Result<McpStatus> {
    let server = app.shared.get::<server::Status>();
    let port = server.port.map_or(app.shared.get::<Settings>().program.Mcp_Port, i32::from);
    let sources = app.shared.services::<dyn ToolSource>();
    let exists = |key: &str| sources.iter().any(|source| source.group() == Some(key));
    let groups = GROUPS.iter().filter(|(key, _)| exists(key));
    Ok(McpStatus {
        running: server.port.is_some(),
        url: server::url(port),
        error: server.error.clone(),
        bridge: server.bridge.as_ref().map(|path| path.display().to_string()),
        groups: groups.map(|(key, name)| McpGroup { key: (*key).to_owned(), name_key: (*name).to_owned() }).collect(),
    })
}
