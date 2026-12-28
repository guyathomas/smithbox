use std::mem;
use std::sync::Arc;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, HistoryId, Project, Result};
use sb_edit::Edit;
use sb_havok::HavokDocument;
use sb_settings::Localization;

use super::files::{Archive, Content, HavokFile, Layer};
use super::store::{view_of, HavokFiles};
use crate::session::{history, FileKind};

/// What a file is to become. `None` removes it, and one that the map doesn't have yet is added.
#[derive(Debug, Clone)]
pub struct NewContent {
    /// As [`HavokFile::name`].
    pub name: String,
    pub document: Option<Arc<HavokDocument>>,
}

/// One undoable edit of the collision or the nav meshes of a map (`CollisionEditorAction`, `FallProtectionAction`,
/// `NavigationModelEditAction`). A tool that also changes something else makes a group of steps.
pub struct HavokStep {
    changes: Vec<(DocId, String, Content)>,
    view: u32,
    description: Description,
}

/// A removed file still belongs to its old archive until the map closes.
/// Use the same destination for the preflight and the undoable edit.
pub(super) fn destination<'a>(
    archives: &[(DocId, &'a Archive)],
    kind: FileKind,
    name: &str,
) -> Result<(DocId, &'a Archive, Option<&'a HavokFile>)> {
    for &(doc, archive) in archives {
        if let Some(file) = archive.find(name) {
            return Ok((doc, archive, Some(file)));
        }
    }
    for &(doc, archive) in archives {
        if archive.takes(name) {
            return Ok((doc, archive, None));
        }
    }
    Err(match Layer::of(name).filter(|_| kind == FileKind::Collision) {
        Some(layer) => AppError::refused(format!("The map cannot store {name} as a {layer:?} collision")),
        None => AppError::refused(format!("The map has no binder for {name}")),
    })
}

/// `None` without files.
pub fn replace_files(
    project: &Project,
    map: DocId,
    kind: FileKind,
    files: Vec<NewContent>,
    description: Description,
) -> Result<Option<HavokStep>> {
    let store = project.parts.get::<HavokFiles>()?;
    let view = view_of(project, map)?;
    let archives = store.archives(map, kind);
    let mut changes = Vec::with_capacity(files.len());
    for NewContent { name, document } in files {
        let (doc, _, known) = destination(&archives, kind, &name)?;
        if let Some(HavokFile { content: Content::Stored, .. }) = known {
            return Err(AppError::invalid(format!("{name} has to be read before it is changed")));
        }
        changes.push((doc, name, document.map_or(Content::Absent, Content::Document)));
    }
    Ok(HavokStep::new(view, changes, description))
}

/// How the history calls an edit of collision.
pub fn describe_collision(project: &Project) -> Description {
    Description::new(project.shared.get::<Localization>().get("MAP_History_Collision"))
}

/// How the history calls new fall protection in a file.
pub fn describe_fall_protection(project: &Project, name: &str) -> Description {
    Description::new(project.shared.get::<Localization>().format("MAP_History_Fall_Protection", &[&name]))
}

impl HavokStep {
    pub(super) fn new(view: u32, changes: Vec<(DocId, String, Content)>, description: Description) -> Option<Self> {
        (!changes.is_empty()).then_some(Self { changes, view, description })
    }

    pub fn history(&self) -> HistoryId {
        history(self.view)
    }

    /// Does it as a step of its [`history`](Self::history), or as a part of the group that runs.
    pub fn run(self, project: &mut Project) -> Result<Changes> {
        project.execute(self.history(), Box::new(self))
    }

    /// Swaps what the files have with what the step keeps.
    fn swap(&mut self, project: &mut Project, is_undo: bool) -> Result<Changes> {
        let store = project.parts.get_mut::<HavokFiles>()?;
        if self.changes.iter().any(|(doc, ..)| !store.archives.contains_key(doc)) {
            return Err(AppError::not_found("The map isn't open any more"));
        }
        // Two changes of one file are undone the other way round
        let changes: Vec<_> = match is_undo {
            true => self.changes.iter_mut().rev().collect(),
            false => self.changes.iter_mut().collect(),
        };
        let mut docs = Vec::new();
        for (doc, name, content) in changes {
            let Some(archive) = store.archives.get_mut(doc) else { continue };
            if archive.find(name).is_none() {
                archive.files.push(HavokFile::new(name));
            }
            if let Some(file) = archive.find_mut(name) {
                mem::swap(&mut file.content, content);
            }
            if !docs.contains(doc) {
                docs.push(*doc);
            }
        }
        Ok(Changes { docs, ids: ChangedIds::All, reveal: None })
    }
}

impl Action for HavokStep {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project, false)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
