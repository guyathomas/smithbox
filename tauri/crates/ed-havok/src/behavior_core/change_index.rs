use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{AppError, Project, Result, TaskContext, VanillaStatus};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;

use super::{Behavior, BehaviorChange, ChangeStatus, Subject, Symbols};
use crate::bank::{file_name, load_original, refresh_statuses, HavokBank};
use crate::doc_model::{HavokDocs, HavokMeta, IndexRole, Place};

/// What an open behavior file changes against the game's copy, its unsaved changes included (`HavokBehaviorChangeIndex.cs`).
#[derive(Debug, Clone)]
pub enum FileChanges {
    /// Not known before [`load_changes`].
    Unknown,
    /// The game doesn't have the file, so that all in it is new.
    New,
    Unchanged,
    /// One of the two is no behavior file.
    Unavailable,
    Compared(Arc<ChangeIndex>),
}

/// The changes of a file, and what they are for each event, variable and object.
#[derive(Debug)]
pub struct ChangeIndex {
    pub changes: Vec<BehaviorChange>,
    objects: HashMap<Place, VanillaStatus>,
    events: Vec<VanillaStatus>,
    variables: Vec<VanillaStatus>,
}

impl ChangeIndex {
    pub fn new(behavior: &Behavior, original: &Behavior, meta: &HavokMeta) -> Self {
        let changes = behavior.changes_since(original, meta);
        let unchanged = |role| vec![VanillaStatus::Unchanged; behavior.names(role).map_or(0, |names| names.len())];
        let mut index = Self {
            changes: Vec::new(),
            objects: HashMap::new(),
            events: unchanged(IndexRole::Event),
            variables: unchanged(IndexRole::Variable),
        };
        for change in &changes {
            let status = match change.status {
                ChangeStatus::Added => VanillaStatus::Added,
                ChangeStatus::Modified => VanillaStatus::Modified,
                ChangeStatus::Removed => continue,
            };
            match &change.subject {
                Subject::Event(Some(event)) => index.events[*event as usize] = status,
                Subject::Variable(Some(variable)) => index.variables[*variable as usize] = status,
                Subject::Object(Some(object)) => drop(index.objects.insert(object.clone(), status)),
                Subject::Event(None) | Subject::Variable(None) | Subject::Object(None) => {}
            }
        }
        Self { changes, ..index }
    }
}

impl FileChanges {
    /// Those of an open file. Kept until it changes, so that only the first question after an edit takes time.
    pub fn of(project: &Project, file: u32) -> Result<Self> {
        let bank = project.parts.get::<HavokBank>()?;
        let (binder, _) = bank.file(file)?;
        let Some(doc) = binder.doc(file) else { return Ok(Self::Unknown) };
        match bank.status_of(&project.parts.get::<ProjectModel>()?.files, file) {
            VanillaStatus::Added => return Ok(Self::New),
            VanillaStatus::Unchanged if !project.documents().is_unsaved(doc) => return Ok(Self::Unchanged),
            _ => {}
        }
        let Some(original) = binder.original(file) else { return Ok(Self::Unknown) };
        if original.document.is_none() {
            return Ok(Self::New);
        }
        let doc = project.parts.get::<HavokDocs>()?.get(doc)?;
        let (Some(symbols), Some(original)) = (Symbols::of(doc), original.behavior()) else {
            return Ok(Self::Unavailable);
        };
        let meta = HavokMeta::of(&project.shared);
        let index = |document: &_| ChangeIndex::new(&Behavior::new(document, &symbols), &original, &meta);
        Ok(Self::Compared(doc.by_changes(index)))
    }

    /// `None` for an object that is the same, and for one without a name.
    pub fn object(&self, object: &Place) -> VanillaStatus {
        self.status(|index| index.objects.get(object))
    }

    pub fn event(&self, event: i32) -> VanillaStatus {
        self.status(|index| index.events.get(usize::try_from(event).ok()?))
    }

    pub fn variable(&self, variable: i32) -> VanillaStatus {
        self.status(|index| index.variables.get(usize::try_from(variable).ok()?))
    }

    fn status<'a>(&'a self, find: impl FnOnce(&'a ChangeIndex) -> Option<&'a VanillaStatus>) -> VanillaStatus {
        match self {
            Self::New => VanillaStatus::Added,
            Self::Compared(index) => find(index).copied().unwrap_or(VanillaStatus::None),
            Self::Unknown | Self::Unchanged | Self::Unavailable => VanillaStatus::None,
        }
    }
}

/// Finds out what [`FileChanges`] needs to know. The game's copy is only read when the open file isn't the same.
pub fn load_changes(cx: &TaskContext, file: u32) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    let (path, name, needs_statuses) = cx.read(|project| {
        let bank = project.parts.get::<HavokBank>()?;
        let (binder, entry) = bank.file(file)?;
        let needs_statuses = bank.needs_statuses(&project.parts.get::<ProjectModel>()?.files, &binder.path);
        Ok((binder.path.clone(), file_name(&entry.name).to_owned(), needs_statuses))
    })?;
    let stage = |done: usize, key: &str| {
        cx.message(format!("{} {name}", words.get(key)));
        cx.progress(done, 3)
    };
    let failed = |error: AppError| {
        let message = format!("{} {}", words.format("HAVOK_Changes_Read_Failed", &[&name]), error.message);
        AppError { message, ..error }
    };
    stage(0, "HAVOK_Changes_Stage_ReadBinder")?;
    if needs_statuses {
        refresh_statuses(cx, &path).map_err(failed)?;
    }
    if let FileChanges::Unknown = cx.read(|project| FileChanges::of(project, file))? {
        stage(1, "HAVOK_Changes_Stage_Parse")?;
        load_original(cx, file).map_err(failed)?;
        stage(2, "HAVOK_Changes_Stage_Compare")?;
        cx.read(|project| FileChanges::of(project, file))?;
    }
    cx.progress(3, 3)
}
