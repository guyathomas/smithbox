//! Loading, unloading, and the editor as the host knows it.

use std::thread;

use sb_contract::{
    AppError, Availability, Descriptor, Editor, ErrorCode, Project, Result, SaveReport, SaveScope, TaskContext,
    UnsavedFile,
};
use sb_edit::{load_current, DocKey, Edit, UnsavedRule};
use sb_project::project_model::{self, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text, Warning};
use sb_settings::{Localization, Settings};

use super::files::Role;
use super::reading::{read_bank, Reading};
use super::{names, pending_files, text_of, Bank, ParamBanks, ParamDoc, Which};
use crate::ac_assembly;
use crate::assets::ParamAssets;
use crate::edit_core::{navigate, reveal, Clipboard, ParamViews};
use crate::ui_tables;
use crate::upgrader::keep_regulation;

/// The editor's id, also for the keys of its documents.
const EDITOR: &str = "param";

/// Reads the params of the project and the game, and [`ParamAssets`] with them. What can't be read is in the log; it fails
/// when the project's main file can't be. A second call replaces everything, also what is unsaved.
pub fn load(cx: &TaskContext) -> Result<()> {
    let docs = load_current(
        cx,
        || {
            let (model, settings, text) = cx.read(|project| {
                let shared = &project.shared;
                let model = project.parts.get::<ProjectModel>()?.clone();
                Ok((model, shared.get::<Settings>(), text_of(shared.get::<Localization>())))
            })?;
            let (assets, warnings) = ParamAssets::load(&model, &settings, &text);
            log(&warnings);
            cx.progress(1, 4)?;

            let game = model.descriptor.project_type;
            let check = || cx.check();
            let reading = Reading {
                vanilla: false,
                project_type: game,
                defs: &assets.defs,
                type_info: &assets.type_info,
                settings: &settings,
                text: &text,
                check: &check,
            };
            let (primary, vanilla) = thread::scope(|scope| {
                let vanilla =
                    scope.spawn(|| read_bank("Vanilla", model.files.vanilla(), &Reading { vanilla: true, ..reading }));
                let primary = read_bank("Primary", model.files.fs(), &reading);
                (
                    primary,
                    vanilla.join().unwrap_or_else(|_| Err(AppError::internal("Reading the game's params broke off"))),
                )
            });
            let ((mut primary, warnings), (vanilla, vanilla_warnings)) = (primary?, vanilla?);
            log(&vanilla_warnings);
            log(&warnings);
            if !primary.has_main_params() {
                return Err(reason(warnings, &text));
            }
            if names::are_restored(game, &settings) {
                let warnings = names::restore(&mut primary, model.files.project(), &text);
                primary.has_restored_names = warnings.is_empty();
                log(&warnings);
            }
            cx.progress(3, 4)?;

            Ok((assets, primary, vanilla))
        },
        |project, (assets, mut primary, mut vanilla)| {
            let views = project.parts.remove::<ParamViews>();
            let old = close(project)?;
            primary.assign_ids(project, true)?;
            vanilla.assign_ids(project, false)?;
            let docs: Vec<_> = primary.docs().map(|doc| doc.id).collect();
            let mut banks = ParamBanks { primary, vanilla, ..ParamBanks::default() };
            banks.add_places(Which::Primary);
            banks.add_places(Which::Vanilla);
            let views = match (views, &old) {
                (Some(views), Some(old)) => views.moved(old, &banks),
                _ => ParamViews::default(),
            };
            project.parts.insert(assets);
            project.parts.insert(crate::ui_shell_lists::ParamListIds::default());
            project.parts.insert(banks);
            project.parts.insert(views);
            ParamViews::announce(project);
            Ok(docs)
        },
    )?;
    // Only so that the first list doesn't wait for it
    if let Err(error) = ParamBanks::refresh_diffs(cx, &docs) {
        tracing::debug!("Params weren't compared: {error}");
    }
    keep_regulation(cx);
    cx.progress(4, 4)
}

/// Reads the params of another project of the same game, to compare with. One with the same name is replaced. The answer is
/// what couldn't be read.
pub fn load_other(cx: &TaskContext, name: &str, files: &ProjectFiles) -> Result<Vec<Warning>> {
    let (mut bank, warnings) = read_other(cx, name, files)?;
    cx.edit(|project| {
        bank.assign_ids(project, false)?;
        let banks = project.parts.get_mut::<ParamBanks>()?;
        banks.remove_other(name);
        banks.others.push(std::mem::take(&mut bank));
        banks.add_places(Which::Other(banks.others.len() - 1));
        Ok(())
    })?;
    Ok(warnings)
}

/// Read a source in isolation. A merge must not alter the banks the user is comparing.
pub(crate) fn read_other(cx: &TaskContext, name: &str, files: &ProjectFiles) -> Result<(Bank, Vec<Warning>)> {
    let (game, defs, type_info, settings, text) = cx.read(|project| {
        let (parts, shared) = (&project.parts, &project.shared);
        let assets = parts.get::<ParamAssets>()?;
        let game = parts.get::<ProjectModel>()?.descriptor.project_type;
        let text = text_of(shared.get::<Localization>());
        Ok((game, assets.defs.clone(), assets.type_info.clone(), shared.get::<Settings>(), text))
    })?;
    let check = || cx.check();
    let reading = Reading {
        vanilla: false,
        project_type: game,
        defs: &defs,
        type_info: &type_info,
        settings: &settings,
        text: &text,
        check: &check,
    };
    let (bank, warnings) = read_bank(name, files.fs(), &reading)?;
    log(&warnings);
    if bank.is_empty() {
        return Err(reason(warnings, &text));
    }
    Ok((bank, warnings))
}

/// Closes the params with all that is unsaved in them, the views and the copied rows. Undo steps that touched them are
/// dropped.
pub fn unload(project: &mut Project) -> Result<()> {
    close(project)?;
    project.parts.remove::<ParamViews>();
    Ok(())
}

fn close(project: &mut Project) -> Result<Option<ParamBanks>> {
    let open = match project.parts.get::<ParamBanks>() {
        Ok(banks) => banks.primary.ids(),
        Err(_) => Vec::new(),
    };
    for doc in open {
        project.close_doc(doc)?;
    }
    ac_assembly::close(project)?;
    ui_tables::close(project)?;
    project.parts.remove::<Clipboard>();
    project.parts.remove::<ParamAssets>();
    Ok(project.parts.remove::<ParamBanks>())
}

fn log(warnings: &[Warning]) {
    for warning in warnings {
        match &warning.error {
            Some(error) if error.message != warning.message => tracing::warn!("{}: {error}", warning.message),
            _ => tracing::warn!("{}", warning.message),
        }
    }
}

/// Why there are no params: the first problem, which is that of the main file.
fn reason(warnings: Vec<Warning>, text: &Text) -> AppError {
    match warnings.into_iter().next() {
        Some(Warning { message, error: Some(error) }) => {
            let details = match error.details {
                Some(details) => format!("{message}\n{details}"),
                None => message,
            };
            AppError { details: Some(details), ..error }
        }
        Some(Warning { message, error: None }) => AppError::new(ErrorCode::Io, message),
        None => AppError::new(ErrorCode::Io, text("PARAM_Data_Setup_PrimaryBank_FAIL", &[])),
    }
}

impl Bank {
    /// Whether the main file was read, and not only a smaller one beside it.
    fn has_main_params(&self) -> bool {
        self.docs().any(|doc| {
            let role = self.files.get(doc.origin.file).map(|file| file.role);
            matches!(role, Some(Role::Game | Role::LooseGame | Role::Loose))
        })
    }

    /// Gives everything its ids. Those of the project are opened as documents: `NpcParam`, `Name.stayparam`.
    fn assign_ids(&mut self, project: &mut Project, is_open: bool) -> Result<()> {
        let doc_id = |project: &mut Project, name: String| match is_open {
            true => project.open_doc(DocKey::new(EDITOR, name), UnsavedRule::Differs),
            false => Ok(sb_contract::DocId(project.new_id())),
        };
        for doc in self.docs.values_mut() {
            let id = doc_id(project, doc.name.clone())?;
            let count =
                u32::try_from(doc.param().rows().len()).map_err(|error| AppError::internal(error.to_string()))?;
            ParamDoc::set_ids(doc, id, project.ids(count));
        }
        for stay in &mut self.stay_params {
            stay.id = doc_id(project, format!("{}.stayparam", stay.name))?;
            stay.uid = project.new_id();
        }
        Ok(())
    }
}

pub struct ParamEditor;

impl Editor for ParamEditor {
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
            tracing::error!("The params weren't closed: {error}");
        }
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let unsaved = project.documents().unsaved(EDITOR);
        unsaved
            .map(|(doc, key)| UnsavedFile { editor: EDITOR.to_owned(), name: key.name().to_owned(), doc: Some(doc) })
            .collect()
    }

    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, |project| {
            let mut files = pending_files(project, scope)?;
            files.extend(ui_tables::pending_files(project));
            Ok(files)
        })
    }

    fn mark_unsaved(&self, project: &mut Project) {
        ac_assembly::mark_unsaved(project);
        let Ok(banks) = project.parts.get::<ParamBanks>() else { return };
        for doc in banks.primary.ids() {
            project.mark_unsaved(doc);
        }
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        reveal(project, view, objects);
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        navigate(project, command)
    }

    // `refuse` isn't there on purpose: C# stops undo while the params are saved, because its writer reads the rows then.
    // Here a save has its own copy.
}
