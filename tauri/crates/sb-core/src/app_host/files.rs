//! What is unsaved, and saving it (`ProjectEntry.GetUnsavedChanges`, `UnsavedChangesPrompt`).

use std::sync::Arc;

use sb_contract::*;
use sb_settings::Localization;

use super::crash::guarded;

/// The unsaved files of all editors. An editor that fails to say counts as unsaved, so that nothing is lost without a word.
pub fn unsaved(project: &Project) -> Vec<UnsavedFile> {
    let mut all = Vec::new();
    for editor in project.shared.editors() {
        match guarded(|| editor.unsaved(project)) {
            Some(files) => all.extend(files),
            None => {
                let name = project.shared.get::<Localization>().format("UNSAVED_Check_Failed", &[&editor.id()]);
                all.push(UnsavedFile { editor: editor.id().to_owned(), name, doc: None });
            }
        }
    }
    all
}

pub(super) fn editor(shared: &Shared, id: &str) -> Result<Arc<dyn Editor>> {
    shared.editor(id).cloned().ok_or_else(|| AppError::not_found(format!("There is no editor \"{id}\"")))
}

pub(super) fn save(cx: &TaskContext, id: &str, scope: SaveScope) -> Result<SaveReport> {
    let editor = editor(cx.shared(), id)?;
    cx.title(cx.shared().get::<Localization>().get("UNSAVED_Saving"));
    let report = editor.save(cx, scope)?;
    log(&report);
    Ok(report)
}

/// Saves everything that is unsaved. An editor that fails doesn't stop the others: it is in the report.
pub(super) fn save_all(cx: &TaskContext) -> Result<SaveReport> {
    let localization = cx.shared().get::<Localization>();
    cx.title(localization.get("UNSAVED_Saving"));
    let unsaved = cx.read(|project| Ok(unsaved(project)))?;
    let mut all = SaveReport::default();
    for editor in cx.shared().editors() {
        if !unsaved.iter().any(|file| file.editor == editor.id()) {
            continue;
        }
        cx.check()?;
        match guarded(|| editor.save(cx, SaveScope::All)) {
            Some(Ok(report)) => all.merge(report),
            // What was asked to stop isn't a failure of this editor
            Some(Err(error)) if error.code == ErrorCode::Cancelled => return Err(error),
            failed => {
                let error = failed.and_then(Result::err);
                let error = error.unwrap_or_else(|| AppError::internal("Something went wrong inside Smithbox"));
                let message = localization.format("UNSAVED_Save_Failed_Log", &[&editor.id()]);
                tracing::error!(details = error.details.as_deref().unwrap_or_default(), "{message}\n{error}");
                all.failed.push(FailedFile { name: editor.id().to_owned(), error });
            }
        }
    }
    log(&all);
    Ok(all)
}

/// The failures are logged where they happen.
pub(super) fn log(report: &SaveReport) {
    report.warnings.iter().for_each(|warning| tracing::warn!("{warning}"));
}
