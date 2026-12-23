use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sb_contract::{Project, Result, TaskContext, VanillaStatus};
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
    /// The game's copy can't be read, or one of the two is no behavior file. Another [`load_changes`] tries again.
    Unavailable,
    Compared(Arc<ChangeIndex>),
    /// The file was edited since it was compared, and [`load_changes`] has to do that again. C# waits half a second after the last
    /// edit. Until then this is what to show, but nothing may be put back by it: its places in lists can be others by now.
    Outdated(Arc<ChangeIndex>),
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

/// What is kept with the game's copy of an open behavior file.
#[derive(Debug, Default)]
pub(crate) struct GameBehavior {
    /// `None` in it when the copy is no behavior file.
    symbols: OnceLock<Option<Symbols>>,
    /// The last comparison, for the state of the open file with this number. `None` in it when one of the two is no behavior file.
    compared: Mutex<Option<(u64, Option<Arc<ChangeIndex>>)>>,
}

impl FileChanges {
    /// Those of an open file, as far as they are known. It never takes long.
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
        match &original.document {
            Ok(Some(_)) => {}
            Ok(None) => return Ok(Self::New),
            Err(_) => return Ok(Self::Unavailable),
        }
        let changes = project.parts.get::<HavokDocs>()?.get(doc)?.changes();
        Ok(match &*original.behavior.compared.lock() {
            Some((made_for, index)) if *made_for == changes => index.clone().map_or(Self::Unavailable, Self::Compared),
            Some((_, Some(index))) => Self::Outdated(index.clone()),
            Some((_, None)) | None => Self::Unknown,
        })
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
            Self::Compared(index) | Self::Outdated(index) => find(index).copied().unwrap_or(VanillaStatus::None),
            Self::Unknown | Self::Unchanged | Self::Unavailable => VanillaStatus::None,
        }
    }
}

/// Finds out what [`FileChanges`] doesn't know yet. The game's copy is only read when the open file isn't the same, and once.
///
/// It takes the project only for moments: a big file takes half a second to compare, and edits don't wait for that.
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
        cx.progress(done, 4)
    };
    stage(0, "HAVOK_Changes_Stage_ReadBinder")?;
    if needs_statuses {
        if let Err(error) = refresh_statuses(cx, &path) {
            // The comparison can do without
            cx.check()?;
            tracing::error!("{error}");
        }
    }
    let known = cx.read(|project| FileChanges::of(project, file))?;
    if matches!(known, FileChanges::New | FileChanges::Unchanged | FileChanges::Compared(_)) {
        return cx.progress(4, 4);
    }
    stage(1, "HAVOK_Changes_Stage_Parse")?;
    load_original(cx, file)?;
    let both = cx.read(|project| {
        let (binder, _) = project.parts.get::<HavokBank>()?.file(file)?;
        let (Some(doc), Some(original)) = (binder.doc(file), binder.original(file)) else { return Ok(None) };
        let Ok(Some(theirs)) = &original.document else { return Ok(None) };
        let doc = project.parts.get::<HavokDocs>()?.get(doc)?;
        Ok(Some((doc.shared(), doc.changes(), Symbols::known(doc), theirs.clone(), original.behavior.clone())))
    })?;
    let Some((ours, changes, symbols, theirs, game)) = both else { return cx.progress(4, 4) };

    stage(2, "HAVOK_Changes_Stage_Index")?;
    let meta = HavokMeta::of(cx.shared());
    let symbols = symbols.unwrap_or_else(|| Symbols::new(&ours).map(Arc::new));
    let their_symbols = game.symbols.get_or_init(|| Symbols::new(&theirs));

    stage(3, "HAVOK_Changes_Stage_Compare")?;
    let index = symbols.zip(their_symbols.as_ref()).map(|(symbols, their_symbols)| {
        let (behavior, original) = (Behavior::new(&ours, &symbols), Behavior::new(&theirs, their_symbols));
        Arc::new(ChangeIndex::new(&behavior, &original, &meta))
    });
    let mut compared = game.compared.lock();
    // Another task can have compared a later state meanwhile
    if compared.as_ref().is_none_or(|(made_for, _)| *made_for <= changes) {
        *compared = Some((changes, index));
    }
    drop(compared);
    cx.progress(4, 4)
}
