use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::edit::{DocId, HistoryId};
use crate::game::Descriptor;
use crate::host::Project;
use crate::task::TaskContext;
use crate::{AppError, Result};

/// The ids of the editors, which are the first part of commands and links, as in `EditorRegistry.cs`. The first two have
/// no switch in the project; `test` is for tests.
pub const EDITOR_IDS: [&str; 23] = [
    "project",
    "settings",
    "file",
    "map",
    "model",
    "material",
    "texture",
    "fx",
    "hkx",
    "tae",
    "cutscene",
    "animation",
    "behavior",
    "param",
    "projectile",
    "facegen",
    "text",
    "gparam",
    "emevd",
    "esd",
    "lua",
    "sound",
    "test",
];

pub fn editor_id(id: &str) -> Option<&'static str> {
    EDITOR_IDS.into_iter().find(|known| *known == id)
}

/// What the shell and the host need from an editor beside its commands. Everything but the first two has a default.
#[allow(unused_variables)]
pub trait Editor: Send + Sync {
    /// One of [`EDITOR_IDS`].
    fn id(&self) -> &'static str;

    /// Whether a project has this editor, as in `EditorConditions.cs`.
    fn available(&self, descriptor: &Descriptor) -> Availability;

    /// Reads its data and puts its parts into the project. An error leaves the editor unavailable, the others go on.
    fn load(&self, cx: &TaskContext) -> Result<()> {
        Ok(())
    }

    /// Removes its parts.
    fn unload(&self, project: &mut Project) {}

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        Vec::new()
    }

    /// Returns when the files are written.
    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        Ok(SaveReport::default())
    }

    /// An edit broke off and nobody knows what it did: everything open counts as unsaved from now on.
    fn mark_unsaved(&self, project: &mut Project) {}

    /// Selects these objects, which an undo or an edit changed.
    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {}

    /// A step of a view was undone or done again, which changed these documents. For an editor whose view can show another file
    /// by then: it shows one of them, so that nothing changes out of sight. It is called before anyone hears of the step.
    fn show_step(&self, project: &mut Project, view: u32, docs: &[DocId]) {}

    /// Follows a link. `command` is what comes after the editor's id: `["select", "new", "NpcParam", "100"]`.
    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        Err(AppError::unsupported(format!("{} has no \"{}\"", self.id(), command.join("/"))))
    }

    /// Why nothing in this history can be edited, undone or redone at the moment.
    fn refuse(&self, project: &Project, history: HistoryId) -> Option<String> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum Availability {
    Available,
    /// Switched off in the project.
    Off,
    /// Not for this game.
    Unsupported,
    /// Works only with another editor, which is off.
    Needs {
        #[ts(type = "string")]
        editor: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UnsavedFile {
    pub editor: String,
    /// As the prompt lists it.
    pub name: String,
    pub doc: Option<DocId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum SaveScope {
    /// What this view shows.
    Current { view: u32 },
    /// Everything unsaved.
    All,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveReport {
    pub saved: Vec<String>,
    /// These are still unsaved.
    pub failed: Vec<FailedFile>,
    pub warnings: Vec<String>,
}

impl SaveReport {
    pub fn merge(&mut self, other: Self) {
        self.saved.extend(other.saved);
        self.failed.extend(other.failed);
        self.warnings.extend(other.warnings);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FailedFile {
    pub name: String,
    pub error: AppError,
}
