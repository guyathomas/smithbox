//! What the page calls. The work is in the other modules.

use sb_contract::event::{LoadState, LogLine, OpenProjectInfo};
use sb_contract::*;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.app_query("project/list", |_, (): ()| todo::<ProjectList>());
    r.app_task("project/open", |_, _: OpenProject| todo::<ProjectId>());
    r.app_edit("project/select", |_, _: ProjectArgs| todo::<()>());
    r.app_task("project/close", |_, _: CloseProject| todo::<()>());
    r.app_task("project/reload", |_, _: CloseProject| todo::<ProjectId>());
    r.app_task("project/save-descriptor", |_, _: ProjectConfiguration| todo::<()>());
    r.app_task("project/remove", |_, _: RemoveProject| todo::<()>());
    r.query("project/editors", |_, (): ()| todo::<Vec<EditorInfo>>());
    r.edit("project/editor-shown", |_, _: EditorShown| todo::<()>());
    r.edit("project/navigate", |_, _: String| todo::<()>());

    r.query("files/unsaved", |_, (): ()| todo::<UnsavedFiles>());
    r.task("files/save", |_, _: SaveFiles| todo::<SaveReport>());
    r.task("files/save-all", |_, (): ()| todo::<SaveReport>());

    r.app_query("log/lines", |_, _: LogLines| todo::<Vec<LogLine>>());
    r.app_query("app/info", |_, (): ()| todo::<AppInfo>());
    r.app_task("app/exit", |_, _: Exit| todo::<()>());

    r.app_query("page/alive", |_, _: PageAlive| todo::<()>());
    r.app_task("page/error", |_, _: PageError| todo::<Option<String>>());
    r.app_query("page/layout", |_, (): ()| todo::<Option<String>>());
    r.app_edit("page/save-layout", |_, _: String| todo::<()>());
}

fn todo<R>() -> Result<R> {
    Err(AppError::unsupported("Not written yet"))
}

/// The answer of `project/list`. Ask again after `projects-changed`.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectList {
    /// Every project the user has, in the order of their files. The sidebar sorts and groups them.
    pub projects: Vec<ListedProject>,
    /// In the order they were opened.
    pub open: Vec<OpenProjectInfo>,
    /// The one whose editors are shown.
    pub selected: Option<ProjectId>,
    /// The guid of the project that is being opened. While its editors load it is in `open` already.
    pub loading: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ListedProject {
    pub configuration: ProjectConfiguration,
    pub game: ProjectType,
    /// The short name of the game: `ER`. Its full name has the key `PROJECT_Enum_ProjectType_ER`.
    pub game_folder: &'static str,
    /// Opened when the program starts.
    pub auto_load: bool,
    pub open: Option<ProjectId>,
    pub state: Option<LoadState>,
}

/// What the user can change about a project. The game is fixed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectConfiguration {
    pub guid: String,
    pub name: String,
    pub project_path: String,
    pub data_path: String,
    /// The group in the sidebar.
    pub folder_tag: String,
    pub enable_external_material_data: bool,
    /// The ids of the editors that are switched on.
    pub editors: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct OpenProject {
    pub guid: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct ProjectArgs {
    pub project: ProjectId,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(optional_fields)]
pub struct CloseProject {
    pub project: ProjectId,
    /// Unsaved changes are dropped. Without it they make the answer `Refused`.
    pub discard: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(optional_fields)]
pub struct RemoveProject {
    pub guid: String,
    pub discard: Option<bool>,
}

/// One of the editors this program has, for the open project.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EditorInfo {
    #[ts(type = "string")]
    pub id: &'static str,
    pub availability: Availability,
    /// null when it isn't available.
    pub state: Option<EditorState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum EditorState {
    Loading,
    Loaded,
    /// The others work. Reloading the project tries again.
    Failed {
        error: AppError,
    },
}

/// Automatic saving saves the editor that was shown last.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(optional_fields)]
pub struct EditorShown {
    pub editor: String,
    pub view: Option<u32>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UnsavedFiles {
    pub files: Vec<UnsavedFile>,
    /// A save is running, which may take some of them off the list: ask again when it is done.
    pub saving: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SaveFiles {
    pub editor: String,
    pub scope: SaveScope,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(optional_fields)]
pub struct LogLines {
    /// Only lines with a higher number.
    pub after: Option<u32>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    /// Where the newest crash log is, or where one would go.
    pub crash_logs: String,
    pub log_file: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(optional_fields)]
pub struct Exit {
    /// As in `project/close`, for every open project.
    pub discard: Option<bool>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct PageAlive {
    /// `document.visibilityState == 'visible'`. A hidden page may be slow to answer and isn't taken for dead.
    pub visible: bool,
}

/// Something in the page failed, such as an editor's component.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(optional_fields)]
pub struct PageError {
    /// The name of the editor or panel.
    pub place: String,
    pub message: String,
    pub stack: Option<String>,
}
