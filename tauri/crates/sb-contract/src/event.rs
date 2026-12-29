use serde::Serialize;
use ts_rs::TS;

use crate::edit::{ChangedIds, DocId, HistoryId};
use crate::editor::UnsavedFile;
use crate::host::ProjectId;
use crate::task::TaskInfo;

/// Tells the page, the viewport and the servers that something changed. Events are small: whoever needs more asks.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Event {
    DocChanged(DocChanged),
    ViewChanged(ViewChanged),
    FilesChanged(FilesChanged),
    Task(TaskInfo),
    Navigate(Navigate),
    ProjectsChanged(ProjectsChanged),
    TexturesSaved(TexturesSaved),
    MaterialsChanged(MaterialsChanged),
    PreviewsChanged(PreviewsChanged),
    Log(LogLine),
    SettingsChanged(SettingsChanged),
    ViewportChanged(ViewportChanged),
    LocaleChanged,
    /// The user wants to close the program. The page asks about what is unsaved and then calls `app/exit`.
    CloseRequested,
}

/// Receives every event. Called on the thread that caused it, one event at a time, so hand it on quickly.
pub trait EventSink: Send + Sync {
    fn send(&self, event: &Event);
}

impl<F: Fn(&Event) + Send + Sync> EventSink for F {
    fn send(&self, event: &Event) {
        self(event);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocChanged {
    pub project: ProjectId,
    pub cause: Cause,
    /// [`Project::version`](crate::Project::version) after the change, which is now the version of these documents.
    pub version: u32,
    pub docs: Vec<DocId>,
    pub ids: ChangedIds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum Cause {
    Edit {
        history: HistoryId,
    },
    Undo {
        history: HistoryId,
    },
    Redo {
        history: HistoryId,
    },
    /// A value shown while it is dragged or typed, or taken back.
    Live {
        history: HistoryId,
    },
    /// Changed without a step in a history, such as a reload.
    Replace,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewChanged {
    pub project: ProjectId,
    pub editor: String,
    pub view: u32,
    pub change: ViewChange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum ViewChange {
    Opened,
    Closed,
    /// Another file, param or map is shown.
    Active,
    Selection,
    Filter,
    /// Steps left its history or came back without an edit, such as when a file was closed.
    History,
}

/// Something that the page shows beside or over the picture of a 3D viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewportChanged {
    pub viewport: u32,
    pub change: ViewportChange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum ViewportChange {
    /// What can be set of its camera. Not where that is.
    Camera,
    /// Which grid its editor works with, and whether that is being moved.
    Grids,
    /// The progress of what is being loaded.
    Loads,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FilesChanged {
    pub project: ProjectId,
    /// All of them, not only those that changed.
    pub unsaved: Vec<UnsavedFile>,
}

/// Containers with textures were written, so scenes and icons that show some of them load them again.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TexturesSaved {
    pub project: ProjectId,
    /// The paths of the containers in the game. None when any of them can be another one.
    pub files: Vec<String>,
}

/// A material edit can settle before the viewports refresh. A save is ready immediately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MaterialsChanged {
    pub project: ProjectId,
    pub saved: bool,
}

/// The cached model pictures of this project were cleared.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PreviewsChanged {
    pub project: ProjectId,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Navigate {
    pub project: ProjectId,
    /// As in the C# program's command queue: `param/select/new/NpcParam/100`.
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectsChanged {
    pub open: Vec<OpenProjectInfo>,
    pub selected: Option<ProjectId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OpenProjectInfo {
    pub id: ProjectId,
    /// Which project in the list it is.
    pub guid: String,
    pub name: String,
    pub state: LoadState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum LoadState {
    Loading,
    Loaded,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    /// Counts up, so that the page can ask for the lines it missed.
    pub number: u32,
    /// Local time, `HH:mm:ss`.
    pub time: String,
    pub level: LogLevel,
    pub priority: LogPriority,
    /// The part of the program it comes from.
    pub source: String,
    pub text: String,
    pub details: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
pub enum LogLevel {
    Debug,
    Information,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
pub enum LogPriority {
    /// In the log window only.
    Low,
    /// Also in the menu bar.
    Normal,
    /// Also as a message box.
    High,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SettingsChanged {
    /// The C# names of the settings that changed. Empty when all may have.
    pub keys: Vec<String>,
}
