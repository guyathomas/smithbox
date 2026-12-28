//! The editor as the host knows it, and reading single effects.

use super::entry::LoadState;
use super::saving::{save, unsaved, unsaved_entries};
use super::{EffectSource, FxBank, GameFormat, EDITOR};
use crate::edits::after_save;
use crate::ui_list::{FxViews, RowIds};
use sb_contract::{
    AppError, Availability, Descriptor, DocId, Editor, Project, Result, SaveReport, SaveScope, Shared, TaskContext,
    UnsavedFile,
};
use sb_edit::{wait_for_saves, Edit, Replaced};
use sb_fxmodel::fx_model::FxEffect;
use sb_project::project_model::{self, ProjectModel};
use sb_project::vfs::Text;
use sb_settings::localization::Argument;
use sb_settings::{Localization, Settings};
use std::sync::Arc;

/// Reads the schema of the game and puts an empty bank in place: [`index`](super::index) fills it. A second call replaces
/// everything, also what is unsaved.
pub fn load(cx: &TaskContext) -> Result<()> {
    wait_for_saves(cx)?;
    let game = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type))?;
    let text = text_of(cx.shared());
    let format = GameFormat::load(game).map_err(|error| {
        let message = text("FX_Data_Failed_Load_Schema", &[&GameFormat::schema_path(game).display().to_string()]);
        failure(message, error)
    })?;
    cx.edit(|project| {
        if project.is_saving() {
            return Err(AppError::conflict(text("FX_Data_Save_Busy", &[])));
        }
        unload(project)?;
        let ignore_asserts = project.shared.get::<Settings>().program.System_Ignore_Read_Asserts;
        project.parts.insert(FxBank::new(format, ignore_asserts, text));
        project.parts.insert(FxViews::default());
        project.parts.insert(RowIds::default());
        Ok(())
    })
}

/// Closes the effects with all that is unsaved in them. Undo steps that touched them are dropped.
pub fn unload(project: &mut Project) -> Result<()> {
    project.take_back()?;
    // Without the bank there is nothing to look through each time a document is closed
    let Some(bank) = project.parts.remove::<FxBank>() else { return Ok(()) };
    let mut docs = bank.entries.keys();
    if let Some(error) = docs.find_map(|doc| project.close_doc(*doc).err()) {
        project.parts.insert(bank);
        return Err(error);
    }
    crate::merge::unload(project);
    Ok(())
}

/// The texts in the language that the user has at the time.
fn text_of(shared: &Shared) -> Text {
    let shared = shared.clone();
    Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        shared.get::<Localization>().format(key, &arguments)
    })
}

/// What went wrong, with the reason behind it.
pub(super) fn failure(message: String, reason: AppError) -> AppError {
    let details = match reason.details {
        Some(details) => format!("{}\n{details}", reason.message),
        None => reason.message,
    };
    AppError { code: reason.code, message, details: Some(details) }
}

/// An effect for a task or the preview: it is read without a lock, which others may need meanwhile, and stays in the bank.
/// Fails when the effect is deleted before it is there. An effect that couldn't be read gives the same error again until
/// it is reloaded.
pub fn load_effect(cx: &TaskContext, doc: DocId) -> Result<Arc<FxEffect>> {
    loop {
        let (request, revision) = cx.read(|project| project.parts.get::<FxBank>()?.request(doc))?;
        let source = match request {
            Request::Done(effect) => return Ok(effect),
            Request::Read(source) => source,
        };
        let read = source.read();
        let effect = cx.edit(|project| project.parts.get_mut::<FxBank>()?.put(doc, revision, read))?;
        if let Some(effect) = effect {
            return Ok(effect);
        }
        // It was reloaded or replaced in the meantime
    }
}

/// An effect for a query or an edit that needs it now.
pub fn open_effect(project: &mut Project, doc: DocId) -> Result<Arc<FxEffect>> {
    project.parts.get_mut::<FxBank>()?.load(doc)
}

/// Drops the unsaved changes inside of an effect, and the undo steps that touched it. Its binders stay as they are set. A new
/// effect has nothing to go back to and stays as it is.
pub fn reload(project: &mut Project, doc: DocId) -> Result<()> {
    if project.parts.get::<FxBank>()?.entry(doc)?.is_new() {
        return Ok(());
    }
    project.replace(&[doc], |project| {
        let bank = project.parts.get_mut::<FxBank>()?;
        let entry = bank.entry_mut(doc)?;
        entry.state = LoadState::Unread;
        entry.revision = entry.revision.wrapping_add(1);
        let is_saved = entry.is_as_saved() && bank.has(doc);
        Ok(if is_saved { Replaced::AsSaved } else { Replaced::Unsaved })
    })?;
    open_effect(project, doc).map(drop)
}

enum Request {
    Done(Arc<FxEffect>),
    Read(EffectSource),
}

impl FxBank {
    fn request(&self, doc: DocId) -> Result<(Request, u32)> {
        let entry = self.entry(doc)?;
        let request = match &entry.state {
            LoadState::Open(effect) => Request::Done(effect.clone()),
            LoadState::Failed(error) => return Err(error.clone()),
            LoadState::Unread => Request::Read(self.source(doc)?),
        };
        Ok((request, entry.revision))
    }

    /// Puts an effect in place that was read from the entry when it had this revision. None if it has another by now.
    fn put(&mut self, doc: DocId, revision: u32, read: Result<Arc<FxEffect>>) -> Result<Option<Arc<FxEffect>>> {
        if !self.has(doc) {
            return Err(self.gone());
        }
        let entry = self.entry(doc)?;
        match &entry.state {
            LoadState::Open(effect) => return Ok(Some(effect.clone())),
            LoadState::Failed(error) => return Err(error.clone()),
            LoadState::Unread if entry.revision != revision => return Ok(None),
            LoadState::Unread => {}
        }
        self.finish(doc, read).map(Some)
    }

    fn finish(&mut self, doc: DocId, read: Result<Arc<FxEffect>>) -> Result<Arc<FxEffect>> {
        let text = self.text.clone();
        let entry = self.entry_mut(doc)?;
        match read {
            Ok(effect) => {
                entry.state = LoadState::Open(effect.clone());
                Ok(effect)
            }
            Err(error) => {
                let binder = entry.binders.first().map(|place| place.path().as_str()).unwrap_or_default();
                let error = failure(text("FX_Data_Failed_Read_Effect", &[&entry.stem, binder]), error);
                tracing::error!("{error}: {}", error.details.as_deref().unwrap_or_default());
                entry.state = LoadState::Failed(error.clone());
                Err(error)
            }
        }
    }

    /// Reads an effect if it isn't yet.
    pub(super) fn load(&mut self, doc: DocId) -> Result<Arc<FxEffect>> {
        match self.request(doc)?.0 {
            Request::Done(effect) => Ok(effect),
            Request::Read(source) => self.finish(doc, source.read()),
        }
    }
}

pub struct FxEditor;

impl Editor for FxEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        load(cx)
    }

    fn unload(&self, project: &mut Project) {
        if let Err(error) = unload(project) {
            tracing::error!("The effects weren't closed: {error}");
        }
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        FxViews::navigate(project, command)
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        unsaved(project)
    }

    /// As in C#, `Current` saves everything too: an effect that was changed before another was selected is easily forgotten.
    fn save(&self, cx: &TaskContext, _scope: SaveScope) -> Result<SaveReport> {
        let report = save(cx, |project| Ok(unsaved_entries(project)))?;
        after_save(cx)?;
        Ok(report)
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let Ok(bank) = project.parts.get::<FxBank>() else { return };
        // Those that no edit can have changed inside, because they aren't loaded, are as they were
        let loaded: Vec<_> = bank.all().filter(|entry| entry.effect().is_some()).map(|entry| entry.id).collect();
        for doc in loaded {
            project.mark_unsaved(doc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::entry::{FxEntry, RecordState, ResourceList};
    use super::super::Packed;
    use super::*;
    use sb_contract::{ErrorCode, ProjectType, VanillaStatus};
    use std::fs;
    use std::path::Path;

    const DOC: DocId = DocId(1);

    fn sample(name: &str) -> Packed {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-fx/tests/fixtures/fxr3");
        Packed::new(&fs::read(folder.join(name)).unwrap())
    }

    /// A bank with one effect, and what a task needs to read it.
    fn bank() -> (FxBank, u32, Result<Arc<FxEffect>>) {
        let text: Text = Arc::new(|key, _| key.to_owned());
        let mut bank = FxBank::new(GameFormat::load(ProjectType::ER).unwrap(), false, text);
        let entry = FxEntry {
            id: DOC,
            effect_id: 300,
            stem: "f000000300".into(),
            versions: [DOC].into(),
            binders: [].into(),
            on_disk: [].into(),
            state: LoadState::Unread,
            packed: Some(sample("small_ER.fxr")),
            revision: 0,
            vanilla: VanillaStatus::Unchanged,
            vanilla_packed: None,
            resource_list: ResourceList::default(),
            is_list_replaced: false,
            removed_lists: Default::default(),
            record: RecordState::default(),
            record_requests: 0,
            has_record: false,
            has_lost_record: false,
            replaces_record: false,
            is_uneven: Arc::default(),
            alias: String::new(),
        };
        bank.entries.insert(DOC, entry);
        bank.add(DOC).unwrap();
        let (Request::Read(source), revision) = bank.request(DOC).unwrap() else { panic!("it isn't read yet") };
        let read = source.read();
        (bank, revision, read)
    }

    #[test]
    fn an_effect_that_was_deleted_meanwhile() {
        let (mut bank, revision, read) = bank();
        bank.remove(DOC).unwrap();
        assert_eq!(bank.put(DOC, revision, read.clone()).unwrap_err().code, ErrorCode::NotFound);
        assert!(matches!(bank.entry(DOC).unwrap().state, LoadState::Unread));
        bank.add(DOC).unwrap();
        assert!(bank.put(DOC, revision, read).unwrap().is_some(), "it is back, and as it was");
    }

    #[test]
    fn an_effect_that_was_reloaded_meanwhile() {
        let (mut bank, revision, read) = bank();
        let entry = bank.entry_mut(DOC).unwrap();
        entry.packed = Some(sample("empty_ER.fxr"));
        entry.revision += 1;
        assert!(bank.put(DOC, revision, read).unwrap().is_none());
        assert!(matches!(bank.entry(DOC).unwrap().state, LoadState::Unread));
    }

    #[test]
    fn an_effect_that_another_task_read() {
        let (mut bank, revision, read) = bank();
        let first = bank.load(DOC).unwrap();
        assert!(Arc::ptr_eq(&bank.put(DOC, revision, read).unwrap().unwrap(), &first));

        let (mut bank, revision, read) = self::bank();
        let error = bank.put(DOC, revision, Err(AppError::invalid("damaged"))).unwrap_err();
        assert_eq!(bank.put(DOC, revision, read).unwrap_err(), error);
        assert_eq!(error.details.as_deref(), Some("damaged"));
    }
}
