//! What the page calls. The work is in the other modules.

use sb_contract::event::{LoadState, Navigate, OpenProjectInfo};
use sb_contract::*;
use sb_edit::Edit;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::keep::{self, Layout};
use super::page::{self, Heartbeat};
use super::projects::{self, Editors};
use super::{crash, files, log, Version};

pub fn register(r: &mut Registry) {
    r.app_query("project/list", |app, (): ()| Ok(projects::list(&app.shared)));
    r.app_task("project/open", |cx, args: OpenProject| {
        projects::open(&cx, &args.guid, args.at_start.unwrap_or_default())
    });
    r.app_edit("project/select", |app, args: ProjectArgs| projects::select(app, args.project));
    r.app_task("project/close", |cx, args: CloseProject| {
        projects::close(&cx, args.project, args.discard.unwrap_or_default())
    });
    r.app_task("project/reload", |cx, args: CloseProject| {
        projects::reload(&cx, args.project, args.discard.unwrap_or_default())
    });
    r.app_task("project/save-descriptor", |cx, args: ProjectConfiguration| projects::save_configuration(&cx, &args));
    r.app_task("project/remove", |cx, args: RemoveProject| {
        projects::remove(&cx, &args.guid, args.discard.unwrap_or_default())
    });
    r.query("project/editors", |project, (): ()| Ok(project.parts.get::<Editors>()?.all.clone()));
    r.edit("project/editor-shown", editor_shown);
    r.edit("project/navigate", navigate);

    r.query("files/unsaved", |project, (): ()| {
        Ok(UnsavedFiles { files: files::unsaved(project), saving: project.is_saving() })
    });
    r.task("files/save", |cx, args: SaveFiles| files::save(&cx, &args.editor, args.scope));
    r.task("files/save-all", |cx, (): ()| files::save_all(&cx));

    r.app_query("log/lines", |_, args: LogLines| Ok(log::lines(args.after.unwrap_or_default())));
    r.app_query("app/info", |app, (): ()| {
        Ok(AppInfo {
            version: app.shared.get::<Version>().0.clone(),
            crash_logs: crash::folder().display().to_string(),
            log_file: log::file().map(|file| file.display().to_string()),
        })
    });
    r.app_task("app/exit", |cx, args: Exit| page::exit(&cx, args.discard.unwrap_or_default()));

    r.app_query("page/alive", |app, args: PageAlive| {
        app.shared.get::<Heartbeat>().beat(args.visible);
        Ok(())
    });
    r.app_task("page/error", |cx, args: PageError| {
        let file = crash::of_page(cx.shared(), &args.place, &args.message, args.stack.as_deref());
        Ok(file.map(|file| file.display().to_string()))
    });
    r.app_query("page/layout", |app, (): ()| Ok(app.shared.get::<Layout>().0.as_deref().map(str::to_owned)));
    r.app_edit("page/save-layout", |app, layout: String| keep::set_layout(&app.shared, &layout));
}

fn editor_shown(project: &mut Project, args: EditorShown) -> Result<()> {
    let id = editor::editor_id(&args.editor);
    let id = id.ok_or_else(|| AppError::invalid(format!("There is no editor \"{}\"", args.editor)))?;
    // Neither has files of its own, so the editor before stays the one that is saved
    if !["project", "settings"].contains(&id) {
        project.parts.get_mut::<Editors>()?.shown = Some((id, args.view));
    }
    Ok(())
}

/// Follows a link in the form of the C# program: `param/select/new/NpcParam/100`. The page then shows that editor.
fn navigate(project: &mut Project, command: String) -> Result<()> {
    let mut parts = command.split('/');
    let name = parts.next().unwrap_or_default();
    let id = editor::editor_id(name).ok_or_else(|| AppError::invalid(format!("There is no editor \"{name}\"")))?;
    let shared = project.shared.clone();
    if let Some(editor) = shared.editor(id) {
        let editors = &project.parts.get::<Editors>()?.all;
        if !editors.iter().any(|editor| editor.id == id && editor.state == Some(EditorState::Loaded)) {
            let message = shared.get::<Localization>().format("APP_Editor_Not_Ready", &[&id]);
            return Err(AppError::not_loaded(message));
        }
        let rest: Vec<_> = parts.collect();
        if !rest.is_empty() {
            editor.navigate(project, &rest)?;
        }
    } else if !["project", "settings"].contains(&id) {
        return Err(AppError::unsupported(shared.get::<Localization>().format("APP_Editor_Not_Ready", &[&id])));
    }
    project.emit(Event::Navigate(Navigate { project: project.id, command }));
    Ok(())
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
#[serde(rename_all = "camelCase")]
#[ts(optional_fields)]
pub struct OpenProject {
    pub guid: String,
    /// The program itself opens it. A failure is then a log line of high priority, as nobody waits for the answer.
    pub at_start: Option<bool>,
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
