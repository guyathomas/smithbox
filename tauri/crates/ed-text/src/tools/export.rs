//! Texts as JSON files (`FmgExporter.cs`), in the format of the C# program.

use std::collections::HashSet;
use std::path::PathBuf;

use sb_contract::{AppError, Project, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_settings::{ExportModifier, ExportType, Localization, Settings, TextContainerCategory};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::words;
use crate::text_core::{
    export_file_name, export_folder, group_of, language_name, write_stored, Container, FmgDoc, StoredFmg,
    StoredFmgContainer, StoredFmgWrapper, TextAssets, TextBanks,
};
use crate::ui::TextViews;

pub(super) fn register(r: &mut Registry) {
    r.query("text/export/name", name_of);
    r.query("text/export/folder", |project, (): ()| Ok(folder(project)?.to_string_lossy().into_owned()));
    r.task("text/export/run", |cx, args: ExportTexts| run(&cx, args));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "TextsToExport")]
pub struct ToExport {
    pub view: u32,
    /// What of the selection: the container, the file or the entries.
    pub scope: ExportType,
    /// Which of the entries.
    pub filter: ExportModifier,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "TextExportName")]
pub struct ExportName {
    /// `item_dlc02-english-10-1000-modified`. Empty when there is a problem.
    pub name: String,
    /// Why the selection can't be exported like this.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ExportTexts {
    #[serde(flatten)]
    pub what: ToExport,
    /// Of the file, without a folder. Null for the name that `text/export/name` gives.
    pub name: Option<String>,
    /// For an export without a question: the name gets what the settings have in front of it, and the time behind it.
    pub quick: bool,
    /// Whether a file with the name may be replaced.
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "TextExportResult")]
pub struct Exported {
    /// The file.
    pub path: String,
    /// Nothing was written, as the file is there already.
    pub exists: bool,
    /// What is in the file.
    pub text: String,
    /// What to tell the user.
    pub message: String,
}

fn folder(project: &Project) -> Result<PathBuf> {
    let settings = project.shared.get::<Settings>();
    Ok(export_folder(&project.parts.get::<ProjectModel>()?.descriptor, &settings.text_editor))
}

/// What a view has selected, as far as the scope needs it.
pub(super) struct Selected<'a> {
    pub container: &'a Container,
    pub fmg: Option<&'a FmgDoc>,
    pub entry: Option<u32>,
}

/// What is there for a scope, or what is missing for it.
pub(super) fn selected(
    project: &Project,
    view: u32,
    scope: ExportType,
) -> Result<std::result::Result<Selected<'_>, String>> {
    let view = project.parts.get::<TextViews>()?.get(view)?;
    let missing = |key: &str| Ok(Err(words(project).get(key).to_owned()));
    let Some(container) = view.container(project)?.filter(|container| container.is_read()) else {
        return missing("TEXT_DataTransfer_Log_No_Container_Selected");
    };
    if scope == ExportType::Container {
        return Ok(Ok(Selected { container, fmg: None, entry: None }));
    }
    let Some(fmg) = view.fmg(project)? else { return missing("TEXT_DataTransfer_Log_No_Text_File_Selected") };
    if scope == ExportType::FMG {
        return Ok(Ok(Selected { container, fmg: Some(fmg), entry: None }));
    }
    // The active one names the export, and its group says which files belong to it
    let selected = view.selected(project)?;
    let active = view.active(project)?.filter(|active| selected.contains(active));
    match active.or(selected.first().copied()) {
        Some(entry) => Ok(Ok(Selected { container, fmg: Some(fmg), entry: Some(entry) })),
        None => missing("TEXT_DataTransfer_Log_No_Text_Entry_Selected"),
    }
}

/// `AutoExportName`
fn name_of(project: &Project, args: ToExport) -> Result<ExportName> {
    let Selected { container, fmg, entry } = match selected(project, args.view, args.scope)? {
        Ok(selected) => selected,
        Err(problem) => return Ok(ExportName { name: String::new(), problem: Some(problem) }),
    };
    let mut name = container.file.name.to_string();
    // The same container is there for each language
    if !matches!(container.language, TextContainerCategory::None | TextContainerCategory::Common) {
        name.push_str(&format!("-{}", language_name(container.language).to_lowercase()));
    }
    if let Some(fmg) = fmg {
        name.push_str(&format!("-{}", fmg.fmg_id));
        if let Some(index) = entry.and_then(|entry| fmg.index(entry)) {
            name.push_str(&format!("-{}", fmg.entries()[index].id));
        }
    }
    name.push_str(match args.filter {
        ExportModifier::ModifiedOnly => "-modified",
        ExportModifier::UniqueOnly => "-unique",
        _ => "",
    });
    Ok(ExportName { name: export_file_name(&name), problem: None })
}

/// `ProcessExport`
fn stored(project: &Project, args: ToExport, name: String) -> Result<StoredFmgContainer> {
    let banks = project.parts.get::<TextBanks>()?;
    let Selected { container, fmg, entry } = selected(project, args.view, args.scope)?.map_err(AppError::refused)?;
    let fmgs: Vec<&FmgDoc> = match (fmg, entry) {
        (None, _) => container.fmgs().iter().collect(),
        (Some(fmg), None) => vec![fmg],
        (Some(fmg), Some(entry)) => {
            let settings = project.shared.get::<Settings>();
            let with_group = settings.text_editor.TextEditor_Text_Export_Include_Grouped_Entries;
            let group = with_group.then(|| group_of(banks, project.parts.get::<TextAssets>().ok()?, entry)).flatten();
            group.map_or_else(|| vec![fmg], |group| group.iter().map(|member| member.fmg).collect())
        }
    };
    let ids: Option<HashSet<i32>> = match (fmg, entry) {
        (Some(fmg), Some(_)) => {
            let selected = project.parts.get::<TextViews>()?.get(args.view)?.selected(project)?;
            Some(selected.iter().filter_map(|entry| Some(fmg.entries()[fmg.index(*entry)?].id)).collect())
        }
        _ => None,
    };
    let mut wrappers = Vec::new();
    for fmg in fmgs {
        let diff = (args.filter != ExportModifier::None).then(|| banks.diff(fmg.id));
        let is_wanted = |entry: u32| match (&diff, args.filter) {
            // A file that the game doesn't have has nothing to compare, as in C#
            (Some(None), _) => false,
            (Some(Some(diff)), ExportModifier::UniqueOnly) => diff.added.contains(&entry),
            (Some(Some(diff)), _) => diff.added.contains(&entry) || diff.modified.contains(&entry),
            (None, _) => true,
        };
        let entries = fmg.entries().iter().zip(fmg.uids());
        let entries =
            entries.filter(|(own, uid)| ids.as_ref().is_none_or(|ids| ids.contains(&own.id)) && is_wanted(**uid));
        let entries: Vec<_> = entries.map(|(own, _)| own).collect();
        if !entries.is_empty() {
            let name = Some(fmg.name.clone());
            let stored = StoredFmg::new(name.clone(), fmg.fmg(), entries);
            wrappers.push(StoredFmgWrapper { name, id: fmg.fmg_id, fmg: Some(stored) });
        }
    }
    Ok(StoredFmgContainer {
        name: Some(name),
        source_container: Some(container.file.name.to_string()),
        source_category: Some(language_name(container.language).to_owned()),
        fmg_wrappers: Some(wrappers),
    })
}

fn run(cx: &TaskContext, args: ExportTexts) -> Result<Exported> {
    let words = cx.shared().get::<Localization>();
    let (name, folder, stored) = cx.read(|project| {
        let ExportName { name, problem } = name_of(project, args.what)?;
        if let Some(problem) = problem {
            return Err(AppError::refused(problem));
        }
        let mut name = args.name.as_deref().map(str::trim).filter(|name| !name.is_empty()).map_or(name, str::to_owned);
        if args.quick {
            let settings = project.shared.get::<Settings>();
            let time = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
            let parts = [settings.text_editor.TextEditor_TextExport_QuickExportPrefix.trim(), &name, &time];
            name = parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
        }
        let name = export_file_name(&name);
        if name.is_empty() {
            return Err(AppError::refused(words.get("TEXT_Exporter_Log_Filename_Empty")));
        }
        let stored = stored(project, args.what, name.clone())?;
        Ok((name, folder(project)?, stored))
    })?;
    let path = folder.join(format!("{name}.json"));
    let shown = path.to_string_lossy().into_owned();
    if !args.overwrite && path.exists() {
        return Ok(Exported { path: shown, exists: true, text: String::new(), message: String::new() });
    }
    let text = write_stored(&stored)?;
    let written = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, &text));
    written.map_err(|error| {
        let message = words.format("TEXT_Exporter_Exported_Text_FAIL", &[&name, &shown]);
        AppError { message: format!("{message} {error}"), ..AppError::from(error) }
    })?;
    let message = words.format("TEXT_Exporter_Exported_Text_PASS", &[&name, &shown]);
    tracing::info!("{message}");
    Ok(Exported { path: shown, exists: false, text, message })
}
