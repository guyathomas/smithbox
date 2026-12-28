//! Loading the lists of files and single models, and the editor as the host knows it.

use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::Arc;

use sb_assets::flver::flver2::Flver2;
use sb_contract::{
    AppError, Availability, Descriptor, DocId, Editor, HistoryId, Project, Result, SaveReport, SaveScope, TaskContext,
    UnsavedFile,
};
use sb_edit::{wait_for_saves, Edit, Replaced};
use sb_project::project_model::{self, ProjectModel};
use sb_project::vfs::Warning;
use sb_settings::{Localization, Settings};

use super::flver0::ModelFile;
use super::reading::{
    is_same, model_names, read_edge_placements, read_flver, read_model, read_vanilla, ModelFiles, Source,
};
use super::views::{history, Begun, Reload};
use super::{pending_files, text, text_of, ModelBank, ModelContainer, ModelMeta, ModelViews, SidecarIndex, EDITOR};
use crate::ui_lists::navigate;

/// Finds the files with models, and reads the names of the fields. No model is read.
pub fn load(cx: &TaskContext) -> Result<()> {
    wait_for_saves(cx)?;
    let text = cx.read(|project| Ok(text_of(project.shared.get::<Localization>())))?;
    let (meta, warnings) = ModelMeta::load(&text);
    for Warning { message, error } in warnings {
        match error {
            Some(error) => tracing::warn!("{message}: {error}"),
            None => tracing::warn!("{message}"),
        }
    }
    let mut meta = Some(meta);
    cx.edit(|project| {
        if project.is_saving() {
            return Err(AppError::conflict("The project is being saved"));
        }
        unload(project)?;
        let model = project.parts.get::<ProjectModel>()?;
        let bank = ModelBank::new(project, &model.locator, model.descriptor.project_type);
        project.parts.insert(bank);
        project.parts.insert(ModelViews::default());
        project.parts.insert(meta.take().unwrap_or_default());
        Ok(())
    })
}

/// Closes all models with what is unsaved in them, and the views.
fn unload(project: &mut Project) -> Result<()> {
    let views = project.parts.get::<ModelViews>().ok();
    let open: Vec<_> = views.iter().flat_map(|views| views.open_views()).map(|(number, _)| number).collect();
    for view in open {
        project.forget(history(view))?;
    }
    let docs: Vec<_> = project.parts.get::<ModelBank>().iter().flat_map(|bank| bank.docs()).map(|doc| doc.id).collect();
    for doc in docs {
        ModelBank::close_doc(project, doc)?;
    }
    project.parts.remove::<ModelViews>();
    project.parts.remove::<ModelBank>();
    project.parts.remove::<ModelMeta>();
    project.parts.remove::<SidecarIndex>();
    Ok(())
}

impl Source {
    pub fn of(project: &Project) -> Result<Self> {
        Ok(Self {
            model: project.parts.get::<ProjectModel>()?.clone(),
            settings: project.shared.get::<Settings>(),
            text: text_of(project.shared.get::<Localization>()),
        })
    }
}

fn source_of(cx: &TaskContext, container: u32) -> Result<(Source, ModelContainer)> {
    cx.read(|project| Ok((Source::of(project)?, project.parts.get::<ModelBank>()?.container(container)?.clone())))
}

/// The names of the models in a file (`PopulateModelList`).
pub fn models_in(cx: &TaskContext, container: u32) -> Result<Vec<String>> {
    let (source, container) = source_of(cx, container)?;
    model_names(&source, &container)
}

/// Reads something of a file without holding the project, and then calls `end` once, also when the task was cancelled or the
/// read panicked. It is read again when a save of the file began meanwhile: a model that was edited, saved and closed since
/// the read must not be opened as it was before, and the two files of a split binder can be from before and after the save.
fn read_then<T, R>(
    cx: &TaskContext,
    container: u32,
    read: impl Fn(&Source, &ModelContainer) -> Result<T>,
    end: impl Fn(&mut Project, Result<T>) -> Result<R>,
) -> Result<R> {
    loop {
        let mut saves = None;
        let result = catch_unwind(AssertUnwindSafe(|| {
            // A save announces its generation before it writes. Starting
            // between that announcement and the saved-state update would
            // let a reload install the new bytes with the old save mark.
            let (source, file) = loop {
                let start = cx.edit(|project| {
                    if project.is_saving() {
                        return Ok(None);
                    }
                    let bank = project.parts.get_mut::<ModelBank>()?;
                    saves = Some(bank.saves(container));
                    let file = bank.container(container)?.clone();
                    Ok(Some((Source::of(project)?, file)))
                })?;
                if let Some(start) = start {
                    break start;
                }
                wait_for_saves(cx)?;
            };
            let read = read(&source, &file)?;
            cx.check().map(|()| read)
        }));
        // It goes on once the lock is free: a panic under it marks every open model as unsaved
        let (result, panic) = match result {
            Ok(result) => (result, None),
            Err(panic) => (Err(AppError::internal("A file couldn't be read")), Some(panic)),
        };
        let done = cx.uncancellable().edit(|project| {
            let now = project.parts.get_mut::<ModelBank>().ok().map(|bank| bank.saves(container));
            // The second time a task that was cancelled doesn't get so far
            if panic.is_none() && saves.is_some() && now.is_some() && now != saves {
                return Ok(None);
            }
            ModelViews::release(project, |project| end(project, result)).map(Some)
        });
        if let Some(panic) = panic {
            resume_unwind(panic);
        }
        if let Some(done) = done? {
            return Ok(done);
        }
    }
}

/// Reads something for a view that is loading, and then changes the project with it. The view isn't loading anymore
/// afterwards, unless it was told to show another model meanwhile. The answer is `None` then.
fn finish_load<T, R>(
    cx: &TaskContext,
    view: u32,
    ticket: u32,
    container: u32,
    read: impl Fn(&Source, &ModelContainer) -> Result<T>,
    then: impl Fn(&mut Project, T) -> Result<R>,
) -> Result<Option<R>> {
    read_then(cx, container, read, |project, read| {
        if !ModelViews::end_load(project, view, ticket) {
            return Ok(None);
        }
        let done = read.and_then(|read| then(project, read));
        ModelViews::enforce_limit(project, view)?;
        done.map(Some)
    })
}

fn read_for_view(source: &Source, container: &ModelContainer, name: &str) -> Result<ModelFiles> {
    let mut files = read_model(source, container, name)?;
    if files.edge.as_ref().is_some_and(|edge| edge.file.is_none()) {
        files.edge_placements = Some(read_edge_placements(source, container, &files.name));
    }
    Ok(files)
}

/// A model that a tool opened has no EDGE placements yet when a view shows it.
fn find_edge_placements(cx: &TaskContext, model: DocId) -> Result<()> {
    let missing = |project: &Project| {
        let bank = project.parts.get::<ModelBank>()?;
        let doc = bank.doc(model).filter(|doc| doc.is_edge_of_map() && doc.edge_placements.is_none());
        doc.map(|doc| Ok((Source::of(project)?, bank.container(doc.container)?.clone(), doc.name.clone()))).transpose()
    };
    let Some((source, container, name)) = cx.read(missing)? else { return Ok(()) };
    let placements = read_edge_placements(&source, &container, &name);
    cx.edit(|project| {
        // It can be closed again
        if let Ok(doc) = project.parts.get_mut::<ModelBank>()?.open_mut(model) {
            doc.edge_placements = Some(placements);
            ModelViews::notify(project, model);
        }
        Ok(())
    })
}

/// Shows a model in a view. Its files are only read when it isn't open. `None` when the view was told to show another one
/// meanwhile; of two calls it is the one that comes later to its first lock of the project.
pub fn show_model(cx: &TaskContext, view: u32, container: u32, name: &str) -> Result<Option<DocId>> {
    show_checked(cx, view, container, name, false, |_| Ok(()))
}

/// Like [show_model], but check a long-running caller's request under
/// the project lock before selecting a model and after reading files.
/// A tool keeps the current selection and undo history when this model is
/// already visible. A cancelled read releases its ticket without publishing.
pub fn show_model_while(
    cx: &TaskContext,
    view: u32,
    container: u32,
    name: &str,
    check: impl Fn(&Project) -> Result<()>,
) -> Result<Option<DocId>> {
    show_checked(cx, view, container, name, true, check)
}

pub(crate) fn show_checked(
    cx: &TaskContext,
    view: u32,
    container: u32,
    name: &str,
    keep_current: bool,
    check: impl Fn(&Project) -> Result<()>,
) -> Result<Option<DocId>> {
    let shown = load_model(cx, view, container, name, keep_current, check)?;
    shown.map_or(Ok(()), |model| find_edge_placements(cx, model))?;
    Ok(shown)
}

fn load_model(
    cx: &TaskContext,
    view: u32,
    container: u32,
    name: &str,
    keep_current: bool,
    check: impl Fn(&Project) -> Result<()>,
) -> Result<Option<DocId>> {
    let ticket = match cx.edit(|project| {
        check(project)?;
        if keep_current {
            let shown = project.parts.get::<ModelViews>()?.get(view)?;
            if let Some(model) = shown.model().filter(|_| shown.loading().is_none()) {
                if project.parts.get::<ModelBank>()?.find(container, name).is_some_and(|found| found.id == model) {
                    return Ok(Begun::Shown(model));
                }
            }
        }
        ModelViews::begin_load(project, view, container, name)
    })? {
        Begun::Shown(model) => return Ok(Some(model)),
        Begun::Reading(ticket) => ticket,
    };
    let read = |source: &Source, file: &ModelContainer| read_for_view(source, file, name);
    finish_load(cx, view, ticket, container, read, |project, files| {
        check(project)?;
        // By its own name it can be open already, in this view or another one
        if !is_same(&files.name, name) {
            match ModelViews::begin_load(project, view, container, &files.name)? {
                Begun::Shown(model) => return Ok(model),
                Begun::Reading(ticket) => ModelViews::end_load(project, view, ticket),
            };
        }
        let model = ModelBank::open_doc(project, container, files)?;
        ModelViews::show(project, view, model)?;
        Ok(model)
    })
}

/// Opens a model without showing it, for a tool that changes many (`LoadForEdit`). One with edits is closed by itself once it
/// is saved and no undo step needs it anymore. When the tool changed nothing it has to call [`close_unused`]. As long as the
/// model has no edits the tool can lose it, and gets `NotFound` then: a view that is told to show it reads it again, and one
/// that shows it closes it when it goes on to another.
pub fn load_for_edit(cx: &TaskContext, container: u32, name: &str) -> Result<DocId> {
    let open = cx.read(|project| Ok(project.parts.get::<ModelBank>()?.find(container, name).map(|doc| doc.id)))?;
    if let Some(open) = open {
        return Ok(open);
    }
    let read = |source: &Source, file: &ModelContainer| read_model(source, file, name);
    read_then(cx, container, read, |project, files| ModelBank::open_doc(project, container, files?))
}

/// Closes a model that no view shows or keeps, that has nothing unsaved and that no undo step needs.
pub fn close_unused(project: &mut Project, model: DocId) -> Result<()> {
    ModelViews::close_unused(project, model)
}

/// The model as it is edited, or else as it is in its file (`GetFlverForReading`).
pub fn flver_for_reading(cx: &TaskContext, container: u32, name: &str) -> Result<Arc<Flver2>> {
    let find = |name: &str| {
        cx.read(|project| Ok(project.parts.get::<ModelBank>()?.find(container, name).map(|doc| doc.flver().clone())))
    };
    if let Some(open) = find(name)? {
        return Ok(open);
    }
    let (source, file) = source_of(cx, container)?;
    let (own_name, flver) = read_flver(&source, &file, name)?;
    // By its own name it can be open
    Ok(find(&own_name)?.unwrap_or_else(|| Arc::new(flver)))
}

fn vanilla_model(source: &Source, container: &ModelContainer, name: &str) -> Result<Option<ModelFile>> {
    let failed = |error: AppError| {
        let message = (source.text)("MODEL_Vanilla_Read_Failed", &[name]);
        AppError { message, ..error.clone() }.with_details(error.to_string())
    };
    read_vanilla(source, container, name).map_err(failed)
}

/// The model as the game has it. `None` when it is only in the project.
pub fn vanilla_flver(cx: &TaskContext, container: u32, name: &str) -> Result<Option<Flver2>> {
    let (source, container) = source_of(cx, container)?;
    Ok(vanilla_model(&source, &container, name)?.map(|model| model.flver))
}

/// Replaces the model that a view shows with that of the game. It is unsaved then, and its history is dropped. The files
/// beside it stay (`RevertModelToVanilla`).
pub fn revert_to_vanilla(cx: &TaskContext, view: u32) -> Result<()> {
    let read = |source: &Source, container: &ModelContainer, name: &str| {
        let missing = || AppError::not_found(format!("The game has no model {name}"));
        vanilla_model(source, container, name)?.ok_or_else(missing)
    };
    replace(cx, view, Replaced::Unsaved, read, ModelBank::replace_model).map(drop)
}

/// Reads the model that a view shows from its file again, with the files beside it. What is unsaved and its history are lost
/// (`ReloadModelFromDisk`).
pub fn reload_from_disk(cx: &TaskContext, view: u32) -> Result<()> {
    let name = replace(cx, view, Replaced::AsSaved, read_for_view, ModelBank::replace_doc)?;
    let text = text_of(cx.shared().get::<Localization>());
    tracing::info!("{}", text("MODEL_Root_Reload_Done", &[&name]));
    Ok(())
}

/// Refresh the active model from a converted character binder, with the same
/// history and selection behavior as reloading the view from disk.
pub fn install_character(project: &mut Project, view: u32, doc: DocId, files: ModelFiles) -> Result<()> {
    if project.parts.get::<ModelViews>()?.get(view)?.model() != Some(doc) || project.documents().is_unsaved(doc) {
        return Err(AppError::conflict("The character view changed during conversion."));
    }
    project.replace(&[doc], |project| ModelBank::replace_doc(project, doc, files).map(|()| Replaced::AsSaved))?;
    ModelViews::show(project, view, doc)
}

/// Gives the name of the model. It stays as it was after an error.
fn replace<T>(
    cx: &TaskContext,
    view: u32,
    replaced: Replaced,
    read: impl Fn(&Source, &ModelContainer, &str) -> Result<T>,
    change: impl Fn(&mut Project, DocId, T) -> Result<()>,
) -> Result<String> {
    let Reload { model, container, name, version, ticket } =
        cx.edit(|project| ModelViews::begin_reload(project, view))?;
    let read = |source: &Source, container: &ModelContainer| read(source, container, &name);
    let done = finish_load(cx, view, ticket, container, read, |project, new| {
        // Edits that another view undid or redid since then are not what the user gave up
        project.check_version(model, version)?;
        project.replace(&[model], |project| change(project, model, new).map(|()| replaced))?;
        ModelViews::show(project, view, model)
    })?;
    done.ok_or_else(|| AppError::conflict("The view shows another model now"))?;
    Ok(name)
}

pub struct ModelEditor;

impl Editor for ModelEditor {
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
            tracing::error!("The models weren't closed: {error}");
        }
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(bank) = project.parts.get::<ModelBank>() else { return Vec::new() };
        let documents = project.documents();
        let unsaved = bank.docs().filter(|doc| documents.is_unsaved(doc.id));
        unsaved
            .map(|doc| UnsavedFile { editor: EDITOR.to_owned(), name: doc.name.clone(), doc: Some(doc.id) })
            .collect()
    }

    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, |project| pending_files(project, scope))
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let Ok(bank) = project.parts.get::<ModelBank>() else { return };
        for doc in bank.docs().map(|doc| doc.id).collect::<Vec<_>>() {
            project.mark_unsaved(doc);
        }
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        navigate(project, command)
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        if let Err(error) = ModelViews::select(project, view, objects, sb_contract::list::SelectMode::Replace) {
            tracing::debug!("Nothing was selected: {error}");
        }
    }

    /// While a model is loaded, an edit would be of the one before.
    fn refuse(&self, project: &Project, history: HistoryId) -> Option<String> {
        let loading = project.parts.get::<ModelViews>().ok()?.get(history.view).ok()?.loading()?;
        Some(text(project, "MODEL_View_Edit_While_Loading", &[&loading.name]))
    }
}
