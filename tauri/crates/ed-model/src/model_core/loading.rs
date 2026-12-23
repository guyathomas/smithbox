//! Loading the lists of files and single models, and the editor as the host knows it.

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

use super::reading::{model_names, read_flver, read_model, read_vanilla, Source};
use super::views::{history, Begun};
use super::{pending_files, text, text_of, ModelBank, ModelContainer, ModelMeta, ModelViews, SidecarIndex, EDITOR};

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

/// Shows a model in a view. Its files are only read when it isn't open. `None` when the view was told to show another one
/// meanwhile.
pub fn show_model(cx: &TaskContext, view: u32, container: u32, name: &str) -> Result<Option<DocId>> {
    let ticket = match cx.edit(|project| ModelViews::begin_load(project, view, container, name))? {
        Begun::Shown(model) => return Ok(Some(model)),
        Begun::Reading(ticket) => ticket,
    };
    let read = source_of(cx, container).and_then(|(source, container)| read_model(&source, &container, name));
    let mut read = Some(read);
    cx.edit(|project| {
        if !ModelViews::end_load(project, view, ticket) {
            return Ok(None);
        }
        let files = read.take().ok_or_else(|| AppError::internal("A model was loaded twice"))??;
        let model = ModelBank::open_doc(project, container, name, files)?;
        ModelViews::show(project, view, model)?;
        Ok(Some(model))
    })
}

/// Opens a model without showing it, for a tool that changes many (`LoadForEdit`). It is closed again when it is saved, or by
/// [`close_unused`] when the tool changed nothing.
pub fn load_for_edit(cx: &TaskContext, container: u32, name: &str) -> Result<DocId> {
    let open = cx.read(|project| Ok(project.parts.get::<ModelBank>()?.find(container, name).map(|doc| doc.id)))?;
    if let Some(open) = open {
        return Ok(open);
    }
    let (source, of) = source_of(cx, container)?;
    let mut files = Some(read_model(&source, &of, name)?);
    cx.edit(|project| {
        let files = files.take().ok_or_else(|| AppError::internal("A model was loaded twice"))?;
        ModelBank::open_doc(project, container, name, files)
    })
}

/// Closes a model that no view shows or keeps, that has nothing unsaved and that no undo step needs.
pub fn close_unused(project: &mut Project, model: DocId) -> Result<()> {
    ModelViews::close_unused(project, model)
}

/// The model as it is edited, or else as it is in its file (`GetFlverForReading`).
pub fn flver_for_reading(cx: &TaskContext, container: u32, name: &str) -> Result<Arc<Flver2>> {
    let open =
        cx.read(|project| Ok(project.parts.get::<ModelBank>()?.find(container, name).map(|doc| doc.flver().clone())))?;
    if let Some(open) = open {
        return Ok(open);
    }
    let (source, container) = source_of(cx, container)?;
    read_flver(&source, &container, name).map(Arc::new)
}

/// The model as the game has it. `None` when it is only in the project.
pub fn vanilla_flver(cx: &TaskContext, container: u32, name: &str) -> Result<Option<Flver2>> {
    let (source, container) = source_of(cx, container)?;
    let failed = |error: AppError| {
        let message = (source.text)("MODEL_Vanilla_Read_Failed", &[name]);
        AppError { message, ..error.clone() }.with_details(error.to_string())
    };
    read_vanilla(&source, &container, name).map_err(failed)
}

/// The file and name of the model that a view shows.
fn shown(project: &Project, view: u32) -> Result<(DocId, u32, String)> {
    let shown = project.parts.get::<ModelViews>()?.get(view)?;
    if let Some(loading) = shown.loading() {
        return Err(AppError::refused(text(project, "MODEL_View_Wait_For_Load", &[&loading.name])));
    }
    let model = shown.model().ok_or_else(|| AppError::not_found("The view shows no model"))?;
    let doc = project.parts.get::<ModelBank>()?.open(model)?;
    Ok((model, doc.container, doc.name.clone()))
}

/// Replaces the model that a view shows with that of the game. It is unsaved then, and its history is dropped. The files
/// beside it stay (`RevertModelToVanilla`).
pub fn revert_to_vanilla(cx: &TaskContext, view: u32) -> Result<()> {
    let (model, container, name) = cx.read(|project| shown(project, view))?;
    let vanilla = vanilla_flver(cx, container, &name)?;
    let missing = || AppError::not_found(format!("The game has no model {name}"));
    let mut vanilla = Some(vanilla.ok_or_else(missing)?);
    cx.edit(|project| {
        let flver = vanilla.take().ok_or_else(|| AppError::internal("A model was replaced twice"))?;
        replace(project, view, model, Replaced::Unsaved, |project| ModelBank::replace_flver(project, model, flver))
    })
}

/// Reads the model that a view shows from its file again, with the files beside it. What is unsaved and its history are lost
/// (`ReloadModelFromDisk`).
pub fn reload_from_disk(cx: &TaskContext, view: u32) -> Result<()> {
    let (model, container, name) = cx.read(|project| shown(project, view))?;
    let (source, of) = source_of(cx, container)?;
    let mut files = Some(read_model(&source, &of, &name)?);
    cx.edit(|project| {
        let files = files.take().ok_or_else(|| AppError::internal("A model was replaced twice"))?;
        replace(project, view, model, Replaced::AsSaved, |project| ModelBank::replace_doc(project, model, files))
    })?;
    tracing::info!("{}", (source.text)("MODEL_Root_Reload_Done", &[&name]));
    Ok(())
}

fn replace(
    project: &mut Project,
    view: u32,
    model: DocId,
    replaced: Replaced,
    change: impl FnOnce(&mut Project) -> Result<()>,
) -> Result<()> {
    if project.parts.get::<ModelViews>()?.get(view)?.model() != Some(model) {
        return Err(AppError::conflict("The view shows another model now"));
    }
    project.replace(&[model], |project| {
        change(project)?;
        Ok(replaced)
    })?;
    ModelViews::show(project, view, model)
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
