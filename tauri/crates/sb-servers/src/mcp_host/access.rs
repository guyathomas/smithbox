//! The project the tools work on, and what the settings let them do. Asked for each call, so a change counts at once.

use std::sync::Arc;

use sb_contract::event::LoadState;
use sb_contract::{Descriptor, ProjectId, Shared};
use sb_core::app_host::Projects;
use sb_settings::Settings;

use super::capture_mode::CaptureMode;
use super::tool::{ToolError, ToolResult};

/// The project that is selected in Smithbox.
pub(super) enum Selected {
    None,
    /// Also when none is selected but one is being opened.
    Loading(Arc<Descriptor>),
    Ready(ProjectId),
}

pub(super) fn selected(shared: &Shared) -> Selected {
    let projects = shared.get::<Projects>();
    let open = projects.selected.and_then(|id| projects.open_project(id).ok());
    match open {
        Some(open) if open.state == LoadState::Loaded => Selected::Ready(open.id),
        open => {
            let guid = open.map(|open| &open.guid).or(projects.loading.as_ref());
            let loading = guid.and_then(|guid| projects.descriptor(guid).ok());
            loading.cloned().map_or(Selected::None, Selected::Loading)
        }
    }
}

pub(super) fn require_project(shared: &Shared) -> ToolResult<ProjectId> {
    match selected(shared) {
        Selected::Ready(id) => Ok(id),
        Selected::Loading(_) => Err(ToolError::new("The project is still loading in Smithbox. Try again in a moment.")),
        Selected::None => {
            Err(ToolError::new("No project is open in Smithbox. Ask the user to open or create a project."))
        }
    }
}

pub(super) fn allows_edits(shared: &Shared) -> bool {
    shared.get::<CaptureMode>().active || shared.get::<Settings>().program.Mcp_Allow_Edits
}

pub(super) fn allows_saving(shared: &Shared) -> bool {
    !shared.get::<CaptureMode>().active && shared.get::<Settings>().program.Mcp_Allow_Saving
}

pub(super) fn allows_file_access(shared: &Shared) -> bool {
    let mode = shared.get::<CaptureMode>();
    if mode.active {
        mode.allow_file_access
    } else {
        shared.get::<Settings>().program.Mcp_Allow_File_Access
    }
}

fn allowed(is_allowed: bool, message: &str) -> ToolResult<()> {
    is_allowed.then_some(()).ok_or_else(|| ToolError::new(message))
}

pub(super) fn require_edits(shared: &Shared) -> ToolResult<()> {
    let message = "Edits are turned off in Smithbox (Settings > System > MCP Server > Allow edits). \
        Ask the user to turn them on.";
    allowed(allows_edits(shared), message)
}

pub(super) fn require_saving(shared: &Shared) -> ToolResult<()> {
    let message = if shared.get::<CaptureMode>().active {
        "This is Smithbox's headless capture mode: saving is never allowed in it."
    } else {
        "Saving is turned off in Smithbox (Settings > System > MCP Server > Allow saving). \
        Ask the user to save in Smithbox, or to turn saving on."
    };
    allowed(allows_saving(shared), message)
}

pub(super) fn require_file_access(shared: &Shared) -> ToolResult<()> {
    let message = if shared.get::<CaptureMode>().active {
        "File access is off in this headless capture mode (start it with --mcp-allow-file-access)."
    } else {
        "File access is turned off in Smithbox (Settings > System > MCP Server > Allow file access). \
        Ask the user to turn it on, or leave out the file path."
    };
    allowed(allows_file_access(shared), message)
}
