//! Loading, unloading, and the editor as the host knows it (`TextData.cs`, `TextBank.cs`).

use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::DcxType;
use sb_contract::{
    AppError, Availability, Call, Descriptor, Editor, Project, ProjectType, Result, SaveReport, SaveScope, TaskContext,
    UnsavedFile,
};
use sb_edit::{load_current, Edit};
use sb_project::project_model::names::culture_key;
use sb_project::project_model::{self, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text, Warning};
use sb_settings::{Assets, Localization, Settings};

use super::containers::{folder_of, is_obsolete, is_unused, language_of, primary_language, primary_language_of};
use super::reading::{in_parallel, is_loose, read_container, to_docs, ReadFile, Reader};
use super::{pending_files, text_of, Container, Naming, Origin, TextAssets, TextBank, TextBanks, Which};
use crate::ui::TextViews;

/// The editor's id, also for the keys of its documents.
pub(super) const EDITOR: &str = "text";

/// Finds the containers of the project and the game and reads those of the primary language, and [`TextAssets`] with them.
/// What can't be read is in the log and left out. A second call replaces everything, also what is unsaved.
///
/// [`preload`] then reads the other languages. The editor starts it by itself; who calls this function does it.
pub fn load(cx: &TaskContext) -> Result<()> {
    load_current(
        cx,
        || {
            let (model, settings, text) = cx.read(|project| {
                let shared = &project.shared;
                let model = project.parts.get::<ProjectModel>()?.clone();
                Ok((model, shared.get::<Settings>(), text_of(shared.get::<Localization>())))
            })?;
            let game = model.descriptor.project_type;
            let (assets, warnings) = TextAssets::load(&Assets::path("FMG"), game, &text);
            log(&warnings);
            cx.progress(1, 10)?;

            let list = model.locator.list(FileKind::Texts);
            let mut primary = TextBank::find("Primary", list, &model.files, false, game, &settings, &text);
            let vanilla = TextBank::find("Vanilla", list, &model.files, true, game, &settings, &text);
            cx.progress(2, 10)?;

            let language = primary_language(game, &settings.text_editor, &assets);
            let reader = Reader::new(game, &settings)?;
            let (ours, theirs) = (primary.origin.clone(), vanilla.origin.clone());
            let wanted: Vec<_> = primary.of_language(language).map(|container| container.file.clone()).collect();
            let read = in_parallel(&wanted, 1, |file| -> Result<_> {
                cx.check()?;
                let ours = ours.as_ref().ok_or_else(|| AppError::internal("The texts have no files"))?;
                Ok(reader.read_pair(file, ours, theirs.as_ref()))
            });
            let mut files = Vec::with_capacity(wanted.len());
            for (file, read) in wanted.into_iter().zip(read) {
                let (read, vanilla) = read?;
                log_failure(&text, &file, "Primary", read.as_ref().err());
                log_failure(&text, &file, "Vanilla", vanilla.as_ref().and_then(|read| read.as_ref().err()));
                files.push((file, read, vanilla));
            }
            // Left out as in C#, where a container without texts would look like an empty one
            primary.containers.retain(|container| {
                !files.iter().any(|(file, read, _)| file.path == container.file.path && read.is_err())
            });
            cx.progress(8, 10)?;

            Ok((game, text, assets, primary, vanilla, files))
        },
        |project, (game, text, assets, primary, mut vanilla, files)| {
            unload(project)?;
            vanilla.set_ids(project);
            let mut banks = TextBanks { primary, vanilla, ..TextBanks::default() };
            banks.primary.set_ids(project);
            for (file, read, vanilla) in files {
                banks.add(project, game, Which::Primary, &file, Some(read))?;
                banks.add(project, game, Which::Vanilla, &file, vanilla)?;
            }
            banks.log_unknown(game, &text);
            project.parts.insert(assets);
            project.parts.insert(banks);
            project.parts.insert(TextViews::default());
            Ok(())
        },
    )?;
    compare_ahead(cx, None);
    cx.progress(10, 10)
}

/// So that the first list of containers doesn't wait for the comparison, while edits wait for the list.
pub(super) fn compare_ahead(cx: &TaskContext, container: Option<u32>) {
    if let Err(error) = TextBanks::refresh_diffs(cx, container) {
        tracing::debug!("Texts weren't compared: {error}");
    }
}

/// Reads the containers of the other languages that the game uses, one after another so that it isn't felt
/// (`PreloadOtherLanguages`). Tools that need one before it is its turn read it themselves.
///
/// Of the primary language it reads all, as [`load`] does. That is for when the user has chosen another one since: whoever
/// changes the preference in an open project calls this, or lookups miss what isn't read.
pub fn preload(cx: &TaskContext) -> Result<()> {
    let (wanted, text) = cx.read(|project| {
        let Ok(banks) = project.parts.get::<TextBanks>() else { return Ok((Vec::new(), None)) };
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let primary = primary_language_of(project)?;
        let is_used = |container: &Container| container.language == primary || !is_unused(game, &container.file.name);
        let is_wanted = |container: &&Container| !container.is_read() && is_used(container);
        let wanted = banks.primary.containers().iter().filter(is_wanted).map(|container| container.id).collect();
        Ok((wanted, Some(text_of(project.shared.get::<Localization>()))))
    })?;
    let mut count = 0;
    for (index, container) in wanted.iter().enumerate() {
        count += usize::from(read_container(cx, *container)?);
        cx.progress(index + 1, wanted.len())?;
    }
    if let Some(text) = text.filter(|_| count > 0) {
        tracing::info!("{}", text("TEXT_Data_Other_Languages_Preloaded", &[&count.to_string()]));
    }
    Ok(())
}

/// Finds the texts of another project of the same game, to compare with or to take over. One with the same name is replaced.
/// Its containers are read by [`read_containers`](super::read_containers), except those of the primary language, which are
/// read already.
pub fn load_other(cx: &TaskContext, name: &str, model: &ProjectModel) -> Result<()> {
    let game = model.descriptor.project_type;
    let language = cx.read(|project| {
        let own = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        if own != game {
            return Err(AppError::invalid(format!("The other project is one of {game:?} instead of {own:?}")));
        }
        primary_language_of(project)
    })?;
    add_other(cx, name, &model.files, model.locator.list(FileKind::Texts))?;
    let wanted = cx.read(|project| {
        let others = &project.parts.get::<TextBanks>()?.others;
        let bank = others.iter().find(|bank| bank.name() == name).ok_or_else(super::gone)?;
        Ok(bank.of_language(language).map(|container| container.id).collect::<Vec<_>>())
    })?;
    super::read_containers(cx, &wanted).map(drop)
}

/// Puts the containers of another project or of a mod beside those of this one, in place of what had the name. None of them is
/// read yet. The list has the files to look for.
pub(crate) fn add_other(cx: &TaskContext, name: &str, files: &ProjectFiles, list: &[FileEntry]) -> Result<()> {
    let (game, settings, text) = cx.read(|project| {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        Ok((game, project.shared.get::<Settings>(), text_of(project.shared.get::<Localization>())))
    })?;
    let mut bank = Some(TextBank::find(name, list, files, false, game, &settings, &text));
    cx.edit(|project| {
        project.parts.get::<TextBanks>()?;
        let mut bank = bank.take().ok_or_else(|| AppError::internal("Texts were loaded twice"))?;
        bank.set_ids(project);
        let banks = project.parts.get_mut::<TextBanks>()?;
        banks.remove_other(name);
        banks.others.push(bank);
        Ok(())
    })
}

/// Closes the texts with all that is unsaved in them. Undo steps that touched them are dropped.
pub fn unload(project: &mut Project) -> Result<()> {
    let open: Vec<_> = match project.parts.get::<TextBanks>() {
        Ok(banks) => banks.primary.docs().map(|doc| doc.id).collect(),
        Err(_) => Vec::new(),
    };
    for doc in open {
        project.close_doc(doc)?;
    }
    project.parts.remove::<TextViews>();
    crate::tools::forget_all(project);
    project.parts.remove::<TextBanks>();
    project.parts.remove::<TextAssets>();
    Ok(())
}

fn log(warnings: &[Warning]) {
    for warning in warnings {
        match &warning.error {
            Some(error) => tracing::warn!("{}: {error}", warning.message),
            None => tracing::warn!("{}", warning.message),
        }
    }
}

pub(super) fn log_failure(text: &Text, file: &FileEntry, bank: &str, error: Option<&AppError>) {
    let Some(error) = error else { return };
    let key = if is_loose(file) { "TEXT_Data_Load_FMG_FAIL" } else { "TEXT_Data_Load_FMG_Container_FAIL" };
    tracing::error!("{}: {error}", text(key, &[&file.name, file.path.as_str(), bank]));
}

impl TextBank {
    /// The containers of a project or game, none of them read.
    fn find(
        name: &str,
        list: &[FileEntry],
        files: &ProjectFiles,
        is_vanilla: bool,
        game: ProjectType,
        settings: &Settings,
        text: &Text,
    ) -> Self {
        let origin = Origin { files: files.clone(), is_vanilla };
        let with_obsolete = settings.text_editor.TextEditor_Container_List_Display_Obsolete_Containers;
        let wanted = list.iter().filter(|file| with_obsolete || !is_obsolete(game, &file.name));
        let mut containers = Vec::new();
        for file in wanted {
            if !origin.fs().exists(&file.path) {
                // What the project added isn't missing in the game
                if !is_vanilla {
                    tracing::error!("{}", text("TEXT_Data_Find_FMG_Container_FAIL", &[file.path.as_str(), name]));
                }
                continue;
            }
            containers.push(Container {
                id: 0,
                file: file.clone(),
                language: language_of(game, file.path.as_str()),
                folder: folder_of(game, file.path.as_str()),
                is_loose: is_loose(file),
                compression: DcxType::None,
                fmgs: None,
                problem: None,
                reading: Arc::new(Mutex::new(())),
            });
        }
        containers.sort_by_cached_key(|container| {
            (container.language.0, container.folder, culture_key(&container.file.name), container.file.path.clone())
        });
        Self { name: name.to_owned(), containers, origin: Some(origin) }
    }

    fn set_ids(&mut self, project: &Project) {
        for container in &mut self.containers {
            container.id = project.new_id();
        }
    }
}

impl TextBanks {
    /// Puts what was read of a file into a bank that isn't open yet.
    fn add(
        &mut self,
        project: &mut Project,
        game: ProjectType,
        which: Which,
        file: &FileEntry,
        read: Option<Result<ReadFile>>,
    ) -> Result<()> {
        let index =
            self.bank(which).and_then(|bank| bank.containers.iter().position(|other| other.file.path == file.path));
        let (Some(index), Some(read)) = (index, read) else { return Ok(()) };
        let read = match read {
            Ok(read) => Ok((read.compression, to_docs(project, game, file, read, which == Which::Primary)?)),
            Err(error) => Err(error),
        };
        self.fill(which, index, read);
        Ok(())
    }

    /// Notes the FMGs that the program has no name for, so that somebody adds them. C# does whenever it shows one.
    fn log_unknown(&self, game: ProjectType, text: &Text) {
        for container in &self.primary.containers {
            for fmg in container.fmgs() {
                let Naming::NotInTable(kind, game_name, table) = fmg.naming else { continue };
                let (id, kind, path) = (fmg.fmg_id.to_string(), format!("{kind:?}"), container.file.path.as_str());
                let arguments = [game_name, &id, &kind, table, &fmg.name, path];
                tracing::warn!("{game:?}: {}", text("TEXT_Util_Log_Missing_Enum_DisplayName", &arguments));
            }
        }
    }
}

pub struct TextEditor;

impl Editor for TextEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        load(cx)?;
        // A task of its own, because the project opens without waiting for it
        let call =
            Call { name: "text/preload".to_owned(), project: Some(cx.project()?), args: serde_json::Value::Null };
        if let Err(error) = cx.host().call(call) {
            tracing::warn!("The texts of the other languages aren't read ahead: {error}");
        }
        Ok(())
    }

    fn unload(&self, project: &mut Project) {
        if let Err(error) = unload(project) {
            tracing::error!("The texts weren't closed: {error}");
        }
    }

    /// One for each container with an unsaved FMG, by its path, as `GetUnsavedFiles` gives them.
    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(banks) = project.parts.get::<TextBanks>() else { return Vec::new() };
        let documents = project.documents();
        let unsaved = banks.primary.containers().iter().filter_map(|container| {
            let doc = container.fmgs().iter().find(|fmg| documents.is_unsaved(fmg.id))?.id;
            let name = container.file.path.as_str().to_owned();
            Some(UnsavedFile { editor: EDITOR.to_owned(), name, doc: Some(doc) })
        });
        let mut unsaved: Vec<_> = unsaved.collect();
        unsaved.sort_by(|a, b| a.name.cmp(&b.name));
        unsaved
    }

    /// `Current` is the container that the view shows.
    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, |project| match scope {
            SaveScope::All => pending_files(project, None),
            SaveScope::Current { view } => {
                let container = project.parts.get::<TextViews>()?.get(view)?.container_id();
                container.map_or(Ok(Vec::new()), |container| pending_files(project, Some(&[container])))
            }
        })
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let Ok(banks) = project.parts.get::<TextBanks>() else { return };
        let docs: Vec<_> = banks.primary.docs().map(|doc| doc.id).collect();
        for doc in docs {
            project.mark_unsaved(doc);
        }
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        let Some(entry) = objects.first() else { return };
        // The view can have been closed meanwhile
        if let Err(error) = TextViews::reveal(project, view, *entry) {
            tracing::debug!("A text entry isn't shown: {error}");
        }
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        TextViews::navigate(project, command)
    }

    // `refuse` isn't there on purpose: a save has its own copy of the texts
}
